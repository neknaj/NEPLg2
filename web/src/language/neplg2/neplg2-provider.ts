// @ts-nocheck

class NEPLg2LanguageProvider {
    // 同期解析ではコードを生成せず、同じ Wasm の読み込み済みの依存先を再利用する。
    static semanticSessions = new WeakMap();

    constructor(options = {}) {
        this.options = options || {};
        this.vfs = this.options.vfs || null;
        this.path = null;
        this.updateCallback = () => {};
        this.text = '';
        this.lex = null;
        this.parse = null;
        this.resolve = null;
        this.semantics = null;
        this.documentVersion = 0;
        this.analysisVersion = 0;
        this.analysisWorker = null;
        this.analysisWorkerCompiler = null;
        this.analysisInput = null;
        this.analysisWorkerRequests = new Map();
        this.nextAnalysisWorkerRequestId = 1;
        this.currentSemanticWorkerRequestId = null;
        this.currentStructuralWorkerRequestId = null;
        this.pendingTimer = null;
        this.pendingIdleCallback = null;
        this.cancelPreparation = null;
        this.pendingStructuralTimer = null;
        this.pendingStructuralIdleCallback = null;
        this.analyzeDelayMs = 80;
        this.structuralAnalyzeDelayMs = 220;
        this.lastUpdatePayload = null;
        this.preview = null;
        this.lastAnalyzedText = '';
        this.analysisQueries = null;
        this.keywordCompletions = [
            'fn', 'impure', 'pub', 'let', 'mut', 'set',
            'if', 'cond', 'then', 'else', 'while', 'do', 'match',
            'trait', 'impl', 'for', 'enum', 'struct',
            'noshadow', 'as', 'block', 'Tuple', 'mlstr', 'unit', 'void', 'true', 'false',
            'bool', 'char', 'str', 'i32', 'i64', 'u8', 'u32', 'u64', 'f32', 'f64',
            '#entry', '#target', '#indent', '#import', '#intrinsic', '#use', '#if',
            '#test', '#capability', '#wasm', '#llvmir', '#include', '#extern',
            '#prelude', '#no_prelude', '@merge',
        ];
    }

    onUpdate(callback) {
        this.updateCallback = callback || (() => {});
    }

    setPath(path) {
        const nextPath = typeof path === 'string' && path.length > 0 ? path : null;
        if (nextPath === this.path) {
            return;
        }
        this.documentVersion += 1;
        this.path = nextPath;
        this._cancelPendingAnalysis();
        this._clearAnalysisState();
        this._publishEmptyPayload();
    }

    dispose() {
        this.analysisVersion++;
        this._cancelPendingAnalysis();
        this.analysisWorker?.terminate();
        this.analysisWorker = null;
        this.updateCallback = () => {};
        this._clearAnalysisState();
    }

    _cancelPendingAnalysis() {
        this.analysisInput = null;
        this.cancelPreparation?.();
        this.cancelPreparation = null;
        if (this.pendingTimer != null) {
            clearTimeout(this.pendingTimer);
            this.pendingTimer = null;
        }
        if (this.pendingIdleCallback != null && typeof window !== 'undefined' && typeof window.cancelIdleCallback === 'function') {
            window.cancelIdleCallback(this.pendingIdleCallback);
            this.pendingIdleCallback = null;
        }
        this._cancelPendingStructuralAnalysis();
        this._cancelActiveAnalysisWorkerRequests('analysis input changed');
    }

    _cancelPendingStructuralAnalysis() {
        if (this.pendingStructuralTimer != null) {
            clearTimeout(this.pendingStructuralTimer);
            this.pendingStructuralTimer = null;
        }
        if (this.pendingStructuralIdleCallback != null && typeof window !== 'undefined' && typeof window.cancelIdleCallback === 'function') {
            window.cancelIdleCallback(this.pendingStructuralIdleCallback);
            this.pendingStructuralIdleCallback = null;
        }
        const hadStructuralWorkerRequest = this.currentStructuralWorkerRequestId != null;
        this.currentStructuralWorkerRequestId = null;
        if (hadStructuralWorkerRequest) {
            this._cancelActiveAnalysisWorkerRequests('structural analysis input changed');
            return;
        }
    }

    _cancelActiveAnalysisWorkerRequests(reason) {
        if (!this.analysisWorker || this.analysisWorkerRequests.size === 0) {
            return;
        }
        const error = new Error(reason || 'analysis cancelled');
        error.name = 'AbortError';
        for (const request of this.analysisWorkerRequests.values()) {
            request.reject(error);
        }
        this.analysisWorkerRequests.clear();
        this.currentSemanticWorkerRequestId = null;
        this.currentStructuralWorkerRequestId = null;
        this.analysisWorker.terminate();
        this.analysisWorker = null;
    }

    _scheduleAnalysis(immediate = false) {
        this.analysisVersion += 1;
        this._cancelPendingAnalysis();
        const version = this.analysisVersion;
        if (immediate) {
            this._analyzeAndPublish(version);
            return;
        }
        if (this.vfs && this.path?.endsWith('.nepl') && this._canUseAnalysisWorker()) {
            this.cancelPreparation = this.options.schedulePreparation?.(this.vfs, this.path, this.text, () => {
                if (version === this.analysisVersion) this._scheduleAnalysis(true);
            });
        }
        this.pendingTimer = setTimeout(() => {
            this.pendingTimer = null;
            if (typeof window !== 'undefined' && typeof window.requestIdleCallback === 'function') {
                this.pendingIdleCallback = window.requestIdleCallback(() => {
                    this.pendingIdleCallback = null;
                    this._analyzeAndPublish(version);
                }, { timeout: 300 });
            } else {
                this._analyzeAndPublish(version);
            }
        }, this.analyzeDelayMs);
    }

    updateText(text) {
        const nextText = text || '';
        const previousText = this.text;
        if (nextText === previousText) {
            return;
        }
        const previousAnalysis = this.lastUpdatePayload?.analysis || null;
        const sourceDocumentVersion = Number.isFinite(previousAnalysis?.sourceDocumentVersion)
            ? Number(previousAnalysis.sourceDocumentVersion)
            : this.documentVersion;
        const sourcePath = Object.prototype.hasOwnProperty.call(previousAnalysis || {}, 'sourcePath')
            ? previousAnalysis.sourcePath
            : this.path;
        this.documentVersion += 1;
        this.text = nextText;
        this.analysisQueries = null;
        if (!this._publishPreview(previousText, { sourceDocumentVersion, sourcePath }) && this.lastUpdatePayload) {
            const provisionalPayload = this._buildIncrementalPayload(previousText, this.text, this.lastUpdatePayload);
            if (provisionalPayload) {
                const payload = this._decoratePayload(this._stripSemanticDerivedPayload(provisionalPayload), 'provisional', {
                    sourceDocumentVersion,
                    sourcePath,
                });
                this.lastUpdatePayload = payload;
                this.updateCallback(payload);
            }
        }
        this._scheduleAnalysis();
    }

    replaceDocument(document) {
        const nextPath = typeof document?.path === 'string' && document.path.length > 0 ? document.path : null;
        const nextText = document?.text || '';
        this._replaceDocument(nextPath, nextText);
    }

    replaceDocumentText(text) {
        this._replaceDocument(this.path, text || '');
    }

    _replaceDocument(path, text) {
        const nextPath = typeof path === 'string' && path.length > 0 ? path : null;
        const nextText = text || '';
        if (nextPath === this.path && nextText === this.text && this._hasMatchingAnalysis()) {
            return;
        }
        this._cancelPendingAnalysis();
        this.documentVersion += 1;
        this.path = nextPath;
        this.text = nextText;
        this._clearAnalysisState();
        if (!this._publishPreview()) this._publishEmptyPayload();
        this._scheduleAnalysis(false);
    }

    // 同じタブの再選択では、予約済みの処理が開始時に最新の入力を取得する。
    // 開始後の再利用には、別のペインが編集した依存先を含む全入力の一致を要求する。
    _hasMatchingAnalysis() {
        if (this.pendingTimer != null || this.pendingIdleCallback != null) return true;
        const previous = this.analysisInput;
        if (!previous || (this.currentSemanticWorkerRequestId == null && !this._hasFreshAnalysis())) return false;
        const compiler = this._canUseAnalysisWorker() ? this._compilerAssets() : null;
        if (!this._sameCompiler(previous.compiler, compiler)) return false;
        if (!compiler && previous.wasm !== this._wasm()) return false;
        const before = previous.vfsSnapshot;
        const after = this._vfsSnapshotForAnalysis();
        if (!before || !after) {
            return before === after && !(this.vfs && this.path?.endsWith('.nepl'));
        }
        const paths = Object.keys(before);
        return paths.length === Object.keys(after).length
            && paths.every(path => Object.hasOwn(after, path) && before[path] === after[path]);
    }

    // 解析用 Worker の起動や実行準備を待たず、現行の本文の字句を通知する。
    _publishPreview(previousText = undefined, options = {}) {
        const bridge = this._analysisBridge();
        if (typeof bridge.previewTokens !== 'function') return false;
        this.preview = bridge.previewTokens(this.text, previousText, this.preview);
        const payload = this._decoratePayload(this._stripSemanticDerivedPayload({
            tokens: this.preview,
            config: { highlightWhitespace: false, highlightIndent: true },
        }), 'provisional', options);
        this.lastUpdatePayload = payload;
        this.updateCallback(payload);
        return true;
    }

    _clearAnalysisState() {
        this.lex = { tokens: [], diagnostics: [] };
        this.parse = null;
        this.resolve = null;
        this.semantics = null;
        this.analysisQueries = null;
        this.lastUpdatePayload = null;
        this.preview = null;
        this.lastAnalyzedText = '';
    }

    _analysisMetadata(freshness, options = {}) {
        const sourceDocumentVersion = Number.isFinite(options.sourceDocumentVersion)
            ? Number(options.sourceDocumentVersion)
            : this.documentVersion;
        const sourcePath = Object.prototype.hasOwnProperty.call(options, 'sourcePath')
            ? options.sourcePath
            : this.path;
        return {
            path: this.path,
            documentVersion: this.documentVersion,
            sourcePath,
            sourceDocumentVersion,
            analysisVersion: this.analysisVersion,
            freshness,
            isFresh: freshness === 'fresh',
        };
    }

    _decoratePayload(payload, freshness, options = {}) {
        if (!payload) {
            return null;
        }
        const tokens = freshness === 'fresh' && this.preview
            ? this._analysisBridge().overlayTokens(this.preview, payload.tokens || [])
            : payload.tokens;
        return {
            ...payload,
            tokens,
            analysis: this._analysisMetadata(freshness, options),
        };
    }

    _stripSemanticDerivedPayload(payload) {
        return {
            ...payload,
            semanticHighlightTokens: [],
            diagnostics: [],
            foldingRanges: [],
            semanticTokens: [],
            inlayHints: [],
        };
    }

    _isCurrentAnalysisInput(version, documentVersion, path, text) {
        return version === this.analysisVersion
            && documentVersion === this.documentVersion
            && path === this.path
            && text === this.text;
    }

    _hasFreshAnalysis() {
        const metadata = this.lastUpdatePayload?.analysis;
        return metadata?.isFresh === true
            && metadata.documentVersion === this.documentVersion
            && metadata.path === this.path
            && this.lastAnalyzedText === this.text;
    }

    _buildIncrementalPayload(previousText, nextText, previousPayload) {
        if (!previousPayload) {
            return null;
        }
        const bridge = this._analysisBridge();
        if (typeof bridge.remapEditorUpdatePayloadForTextChange !== 'function') {
            return null;
        }
        return bridge.remapEditorUpdatePayloadForTextChange(previousText, nextText, previousPayload);
    }

    _wasm() {
        return window.wasmBindings || null;
    }

    _compilerAssets() {
        const assets = this.options.compilerAssets || window.NEPLg2CompilerAssets || null;
        if (!assets?.moduleUrl || !assets?.wasmUrl) {
            return null;
        }
        return {
            moduleUrl: String(assets.moduleUrl),
            wasmUrl: String(assets.wasmUrl),
        };
    }

    _canUseAnalysisWorker() {
        return typeof Worker !== 'undefined'
            && this._compilerAssets() !== null;
    }

    _sameCompiler(left, right) {
        return left?.moduleUrl === right?.moduleUrl && left?.wasmUrl === right?.wasmUrl;
    }

    _analysisWorkerInstance(compiler) {
        if (typeof Worker === 'undefined' || !compiler) return null;
        if (this.analysisWorker) {
            if (this._sameCompiler(this.analysisWorkerCompiler, compiler)) return this.analysisWorker;
            // 同じ JS モジュールが以前の Wasm インスタンスを保持する場合も、新しい組を使用する。
            this._cancelActiveAnalysisWorkerRequests('compiler changed');
            this.analysisWorker?.terminate();
        }
        this.analysisWorkerCompiler = compiler;
        const worker = new Worker('dist_ts/language/neplg2/neplg2-analysis-worker.js', { type: 'module' });
        worker.onmessage = (event) => {
            if (this.analysisWorker === worker) this._handleAnalysisWorkerMessage(event.data || {});
        };
        const failed = (message) => {
            if (this.analysisWorker !== worker) return;
            this._rejectAnalysisWorkerRequests(new Error(message));
            this.analysisWorker = null;
            worker.terminate();
        };
        worker.onerror = (event) => failed(event?.message || 'analysis worker failed');
        worker.onmessageerror = () => failed('could not receive the analysis result');
        this.analysisWorker = worker;
        return this.analysisWorker;
    }

    _rejectAnalysisWorkerRequests(error) {
        for (const request of this.analysisWorkerRequests.values()) {
            request.reject(error);
        }
        this.analysisWorkerRequests.clear();
        this.currentSemanticWorkerRequestId = null;
        this.currentStructuralWorkerRequestId = null;
    }

    _handleAnalysisWorkerMessage(message) {
        const requestId = Number(message?.requestId);
        const request = this.analysisWorkerRequests.get(requestId);
        if (!request) {
            return;
        }
        this.analysisWorkerRequests.delete(requestId);
        if (message?.type === 'analysis-error') {
            request.reject(new Error(String(message.message || 'analysis worker error')));
            return;
        }
        request.resolve(message);
    }

    _postAnalysisWorkerRequest(message) {
        const compiler = this._compilerAssets();
        const worker = this._analysisWorkerInstance(compiler);
        if (!worker || !compiler) {
            return null;
        }
        const requestId = this.nextAnalysisWorkerRequestId++;
        const request = {
            ...message,
            requestId,
            compiler,
        };
        const promise = new Promise((resolve, reject) => {
            this.analysisWorkerRequests.set(requestId, { resolve, reject });
            try {
                worker.postMessage(request);
            } catch (error) {
                this.analysisWorkerRequests.delete(requestId);
                reject(error);
            }
        });
        if (message.type === 'analyze') {
            this.analysisInput = { compiler, vfsSnapshot: request.vfsSnapshot };
            if (this.vfs) {
                this.cancelPreparation = this.options.trackPreparation?.(this.vfs, request, promise);
            }
        }
        return { requestId, promise };
    }

    _analysisBridge() {
        if (typeof window === 'undefined' || !window.NEPLPlaygroundLanguageAnalysis) {
            throw new Error('NEPLPlaygroundLanguageAnalysis is required');
        }
        return window.NEPLPlaygroundLanguageAnalysis;
    }

    _analysisSnapshot(path = this.path) {
        return {
            path,
            sourcePath: path,
            activePath: path,
            lex: this.lex,
            parse: this.parse,
            resolve: this.resolve,
            semantics: this.semantics,
        };
    }

    _vfsSnapshotForAnalysis(path = this.path, text = this.text) {
        if (!path || !String(path).endsWith('.nepl')) {
            return null;
        }
        if (!this.vfs || typeof this.vfs.serializeForCompile !== 'function') {
            return null;
        }
        try {
            const snapshot = { ...this.vfs.serializeForCompile() };
            snapshot[path] = text;
            return snapshot;
        } catch (error) {
            console.warn('[NEPLg2LanguageProvider] VFS snapshot failed, falling back to inline semantics:', error);
            return null;
        }
    }

    _analyzeSemantics(wasm, path = this.path, text = this.text) {
        const vfsSnapshot = this._vfsSnapshotForAnalysis(path, text);
        this.analysisInput = { compiler: null, wasm, vfsSnapshot };
        if (vfsSnapshot && typeof wasm.CompilerSession?.prototype?.analyze_semantics_with_vfs === 'function') {
            let session = NEPLg2LanguageProvider.semanticSessions.get(wasm);
            if (!session) {
                session = new wasm.CompilerSession();
                NEPLg2LanguageProvider.semanticSessions.set(wasm, session);
            }
            return session.analyze_semantics_with_vfs(path, text, vfsSnapshot);
        }
        if (vfsSnapshot && typeof wasm.analyze_semantics_with_vfs === 'function') {
            return wasm.analyze_semantics_with_vfs(path, text, vfsSnapshot);
        }
        return wasm.analyze_semantics(text);
    }

    _publishEmptyPayload() {
        const bridge = this._analysisBridge();
        const payload = this._decoratePayload(bridge.buildEditorUpdatePayloadFromAnalysis(this.text, this._analysisSnapshot()), 'empty');
        this.lastUpdatePayload = payload;
        this.updateCallback(payload);
    }

    _analyzeAndPublish(version) {
        if (version !== this.analysisVersion) return;
        this.cancelPreparation?.();
        this.cancelPreparation = null;
        const analysisDocumentVersion = this.documentVersion;
        const analysisPath = this.path;
        const analysisText = this.text;
        if (this._canUseAnalysisWorker()) {
            this._analyzeAndPublishWithWorker(version, analysisDocumentVersion, analysisPath, analysisText);
            return;
        }
        this._analyzeAndPublishSynchronously(version, analysisDocumentVersion, analysisPath, analysisText);
    }

    _analyzeAndPublishWithWorker(version, analysisDocumentVersion, analysisPath, analysisText) {
        const request = this._postAnalysisWorkerRequest({
            type: 'analyze',
            path: analysisPath,
            text: analysisText,
            vfsSnapshot: this._vfsSnapshotForAnalysis(analysisPath, analysisText),
        });
        if (!request) {
            this._analyzeAndPublishSynchronously(version, analysisDocumentVersion, analysisPath, analysisText);
            return;
        }
        this.currentSemanticWorkerRequestId = request.requestId;
        request.promise.then((message) => {
            if (this.currentSemanticWorkerRequestId !== request.requestId) {
                return;
            }
            this.currentSemanticWorkerRequestId = null;
            if (!this._isCurrentAnalysisInput(version, analysisDocumentVersion, analysisPath, analysisText)) {
                return;
            }
            this.lex = message.lex || { tokens: [], diagnostics: [] };
            this.parse = message.parse || null;
            this.resolve = message.resolve || null;
            this.semantics = message.semantics || null;
            this.analysisQueries = null;
            const payload = this._decoratePayload(message.payload || this._analysisBridge().buildEditorUpdatePayloadFromAnalysis(analysisText, this._analysisSnapshot(analysisPath)), 'fresh', {
                sourceDocumentVersion: analysisDocumentVersion,
                sourcePath: analysisPath,
            });
            this.lastUpdatePayload = payload;
            this.lastAnalyzedText = analysisText;
            this.updateCallback(payload);
            this._scheduleStructuralAnalysis(version, analysisText, analysisDocumentVersion, analysisPath);
        }).catch((error) => {
            if (!this._isCurrentAnalysisInput(version, analysisDocumentVersion, analysisPath, analysisText)) {
                return;
            }
            this.analysisInput = null;
            this.currentSemanticWorkerRequestId = null;
            console.warn('[NEPLg2LanguageProvider] analysis worker failed:', error);
            this._publishAnalysisFailurePayload(analysisText, analysisDocumentVersion, analysisPath, error);
        });
    }

    _publishAnalysisFailurePayload(text, documentVersion, path, error) {
        this.lex = { tokens: [], diagnostics: [] };
        this.parse = null;
        this.resolve = null;
        this.semantics = null;
        this.analysisQueries = null;
        const bridge = this._analysisBridge();
        const payloadBase = bridge.buildEditorUpdatePayloadFromAnalysis(text, this._analysisSnapshot(path));
        const payload = this._decoratePayload({
            ...payloadBase,
            diagnostics: [{
                startIndex: 0,
                endIndex: 0,
                message: `analysis worker failed: ${String(error?.message || error)}`,
                severity: 'error',
            }],
        }, 'fresh', {
            sourceDocumentVersion: documentVersion,
            sourcePath: path,
        });
        this.lastUpdatePayload = payload;
        this.lastAnalyzedText = text;
        this.updateCallback(payload);
    }

    _analyzeAndPublishSynchronously(version, analysisDocumentVersion, analysisPath, analysisText) {
        const wasm = this._wasm();
        if (!wasm || typeof wasm.analyze_lex !== 'function') {
            this.lex = { tokens: [], diagnostics: [] };
            this.parse = null;
            this.resolve = null;
            this.semantics = null;
            this.analysisQueries = null;
            const bridge = this._analysisBridge();
            if (!this._isCurrentAnalysisInput(version, analysisDocumentVersion, analysisPath, analysisText)) {
                return;
            }
            const payload = this._decoratePayload(bridge.buildEditorUpdatePayloadFromAnalysis(analysisText, this._analysisSnapshot(analysisPath)), 'fresh', {
                sourceDocumentVersion: analysisDocumentVersion,
                sourcePath: analysisPath,
            });
            this.lastUpdatePayload = payload;
            this.lastAnalyzedText = analysisText;
            this.updateCallback(payload);
            return;
        }

        const fallbackDiagnostics = [];
        this.lex = { tokens: [], diagnostics: [] };
        this.parse = null;
        this.resolve = null;
        this.semantics = null;

        if (typeof wasm.analyze_semantics === 'function') {
            try {
                this.semantics = this._analyzeSemantics(wasm, analysisPath, analysisText);
                // analyze_semantics now includes tokens and name_resolution payloads
                this.lex = {
                    tokens: this.semantics.tokens || [],
                    diagnostics: (this.semantics.diagnostics || []).filter((d: any) => d.stage === 'lex')
                };
                this.resolve = this.semantics.name_resolution || null;
                this.parse = {
                    ok: this.semantics.ok,
                    module: null,
                    diagnostics: [] // We use this.semantics.diagnostics for everything
                };
            } catch (e) {
                this.analysisInput = null;
                console.error('[NEPLg2LanguageProvider] analyze_semantics failed:', e);
                fallbackDiagnostics.push({
                    startIndex: 0,
                    endIndex: 0,
                    message: `analyze_semantics failed: ${String(e?.message || e)}`,
                    severity: 'error',
                });
            }
        }

        if (!this._isCurrentAnalysisInput(version, analysisDocumentVersion, analysisPath, analysisText)) {
            return;
        }

        this.analysisQueries = null;
        const bridge = this._analysisBridge();
        const payloadBase = bridge.buildEditorUpdatePayloadFromAnalysis(analysisText, this._analysisSnapshot(analysisPath));
        const payload = this._decoratePayload({
            ...payloadBase,
            diagnostics: [...(payloadBase.diagnostics || []), ...fallbackDiagnostics].sort((a, b) => a.startIndex - b.startIndex || a.endIndex - b.endIndex),
        }, 'fresh', {
            sourceDocumentVersion: analysisDocumentVersion,
            sourcePath: analysisPath,
        });
        this.lastUpdatePayload = payload;
        this.lastAnalyzedText = analysisText;
        this.updateCallback(payload);
        this._scheduleStructuralAnalysis(version, analysisText, analysisDocumentVersion, analysisPath);
    }

    _scheduleStructuralAnalysis(version, text, documentVersion, path) {
        this._cancelPendingStructuralAnalysis();
        const run = () => {
            this.pendingStructuralIdleCallback = null;
            if (!this._isCurrentAnalysisInput(version, documentVersion, path, text)) {
                return;
            }
            if (this._canUseAnalysisWorker()) {
                this._requestStructuralParseWithWorker(version, text, documentVersion, path);
                return;
            }
            if (this._ensureStructuralParse()) {
                this._publishStructuralPayload(text, documentVersion, path);
            }
        };
        this.pendingStructuralTimer = setTimeout(() => {
            this.pendingStructuralTimer = null;
            if (typeof window !== 'undefined' && typeof window.requestIdleCallback === 'function') {
                this.pendingStructuralIdleCallback = window.requestIdleCallback(run, { timeout: 900 });
            } else {
                run();
            }
        }, this.structuralAnalyzeDelayMs);
    }

    _requestStructuralParseWithWorker(version, text, documentVersion, path) {
        const request = this._postAnalysisWorkerRequest({
            type: 'parse',
            text,
        });
        if (!request) {
            if (this._ensureStructuralParse()) {
                this._publishStructuralPayload(text, documentVersion, path);
            }
            return;
        }
        this.currentStructuralWorkerRequestId = request.requestId;
        request.promise.then((message) => {
            if (this.currentStructuralWorkerRequestId !== request.requestId) {
                return;
            }
            this.currentStructuralWorkerRequestId = null;
            if (!this._isCurrentAnalysisInput(version, documentVersion, path, text)) {
                return;
            }
            this.parse = {
                ...(this.parse || {}),
                module: message.module || null,
                diagnostics: [],
            };
            if (this.parse?.module) {
                this._publishStructuralPayload(text, documentVersion, path);
            }
        }).catch((error) => {
            if (this._isCurrentAnalysisInput(version, documentVersion, path, text)) {
                if (this.currentStructuralWorkerRequestId === request.requestId) this.currentStructuralWorkerRequestId = null;
                console.warn('[NEPLg2LanguageProvider] structural analysis worker failed:', error);
            }
        });
    }

    _publishStructuralPayload(text, documentVersion, path) {
        const bridge = this._analysisBridge();
        // 構文木の到着時も、同じ版の字句、型、診断をそのまま使う。
        if (this._hasFreshAnalysis() && typeof bridge.foldingRangesFromParse === 'function') {
            this.lastUpdatePayload = {
                ...this.lastUpdatePayload,
                foldingRanges: bridge.foldingRangesFromParse(this.parse),
            };
            this.updateCallback(this.lastUpdatePayload);
            return;
        }
        const payload = this._decoratePayload(bridge.buildEditorUpdatePayloadFromAnalysis(text, this._analysisSnapshot(path)), 'fresh', {
            sourceDocumentVersion: documentVersion,
            sourcePath: path,
        });
        this.lastUpdatePayload = payload;
        this.updateCallback(payload);
    }

    _ensureStructuralParse() {
        if (this.parse?.module && this.lastAnalyzedText === this.text) {
            return true;
        }
        const wasm = this._wasm();
        if (!wasm || typeof wasm.analyze_parse !== 'function') {
            return false;
        }
        try {
            const parsePayload = wasm.analyze_parse(this.text);
            this.parse = {
                ...(this.parse || {}),
                module: parsePayload?.module || null,
                diagnostics: [],
            };
            return Boolean(this.parse?.module);
        } catch (error) {
            console.warn('[NEPLg2LanguageProvider] structural parse failed:', error);
            return false;
        }
    }

    _query(method, index) {
        const bridge = this._analysisBridge();
        if (typeof bridge.createAnalysisQueries !== 'function') {
            return bridge[method + 'FromAnalysis'](this.text, this._analysisSnapshot(), index);
        }
        this.analysisQueries ??= bridge.createAnalysisQueries(this.text, this._analysisSnapshot());
        this.analysisQueries.setParse(this.parse);
        return this.analysisQueries[method](index);
    }

    getTokenInsight(index) {
        if (!this._hasFreshAnalysis()) {
            return null;
        }
        return this._query('getTokenInsight', index);
    }

    async getHoverInfo(index) {
        if (!this._hasFreshAnalysis()) {
            return null;
        }
        return this._query('getHoverInfo', index);
    }

    async getDefinitionLocation(index) {
        if (!this._hasFreshAnalysis()) {
            return null;
        }
        return this._query('getDefinitionLocation', index);
    }

    async getDefinitionCandidates(index) {
        const insight = this.getTokenInsight(index);
        return insight ? insight.definitionCandidates : [];
    }

    async getOccurrences(index) {
        if (!this._hasFreshAnalysis()) {
            return [];
        }
        return this._query('getOccurrences', index);
    }

    // 入力中の字句列は現在の本文と同じ UTF-16 座標を持つ。
    // 意味解析の完了前も文字列とコメントを補完対象から除外できる。
    _tokenBefore(index) {
        const tokens = this.preview;
        if (!tokens?.length || index <= 0) return null;
        let low = 0, high = tokens.length;
        while (low < high) {
            const mid = (low + high) >>> 1;
            if (tokens[mid].startIndex < index) low = mid + 1;
            else high = mid;
        }
        const token = tokens[low - 1];
        return token?.endIndex >= index ? token : null;
    }

    _completionRange(index) {
        const text = this.text;
        let start = index;
        let end = index;
        while (start > 0 && /[A-Za-z0-9_]/.test(text[start - 1])) start--;
        while (end < text.length && /[A-Za-z0-9_]/.test(text[end])) end++;
        const marker = text[start - 1];
        if (marker === '#' || marker === '@') start--;
        return { start, end, prefix: text.slice(start, index).toLowerCase() };
    }

    async getNextWordBoundary(index, direction) {
        const s = this.text || '';
        if (direction === 'left') {
            let i = Math.max(0, index - 1);
            while (i > 0 && /\s/.test(s[i])) i--;
            while (i > 0 && /[A-Za-z0-9_]/.test(s[i - 1])) i--;
            if (s.codePointAt(i - 1) > 0xffff) i--;
            return { targetIndex: i };
        }
        let i = Math.min(s.length, index);
        while (i < s.length && /[A-Za-z0-9_]/.test(s[i])) i++;
        while (i < s.length && /\s/.test(s[i])) i++;
        // 空白と識別子以外の文字でも、次の文字境界まで進む。
        if (i === index && i < s.length) i += s.codePointAt(i) > 0xffff ? 2 : 1;
        return { targetIndex: i };
    }

    _collectCompletionSymbols() {
        if (!this._hasFreshAnalysis()) {
            return [];
        }
        const names = new Map();
        const defs = Array.isArray(this.resolve?.definitions) ? this.resolve.definitions : [];
        for (const d of defs) {
            if (!d?.name) continue;
            names.set(d.name, {
                label: String(d.name),
                type: d.kind === 'fn' || d.kind === 'fn_alias' ? 'function' : 'variable',
                detail: String(d.kind || ''),
                insertText: String(d.name),
            });
        }

        const byName = this.resolve?.by_name;
        if (byName && typeof byName === 'object') {
            for (const k of Object.keys(byName)) {
                if (!names.has(k)) {
                    names.set(k, {
                        label: k,
                        type: 'variable',
                        detail: 'name',
                        insertText: k,
                    });
                }
            }
        }
        return [...names.values()];
    }

    async getCompletions(index, { automatic = false } = {}) {
        const { start, end, prefix } = this._completionRange(index);
        if (automatic && !prefix) return [];
        const kind = this._tokenBefore(index)?.type;
        if (kind === 'comment' || kind?.startsWith('doc-') || kind === 'literal-string'
            || kind === 'literal-char' || kind === 'default') return [];

        // 候補の抽出と確定で同じ字句範囲を使う。カーソルの右側に残る
        // 同じ識別子も置換する。関数値を表す @ は関数名の外に残す。
        const candidates = new Map();
        const add = (item, from = start) => {
            const label = item.label;
            const typed = from === start ? prefix : prefix.slice(1);
            if (!label.toLowerCase().startsWith(typed)) return;
            const replacement = this.text.slice(start, from) + item.insertText;
            if (automatic && replacement === this.text.slice(start, end)) return;
            candidates.set(replacement, { ...item, range: { start: from, end } });
        };
        for (const kw of this.keywordCompletions) {
            add({ label: kw, type: 'keyword', insertText: kw });
        }
        if (!prefix.startsWith('#')) {
            for (const item of this._collectCompletionSymbols()) {
                if (prefix.startsWith('@')) {
                    if (item.type === 'function') add(item, start + 1);
                } else {
                    add(item);
                }
            }
        }
        return [...candidates.values()];
    }

    async getIndentation(index) {
        const lineStart = index > 0 ? this.text.lastIndexOf('\n', index - 1) + 1 : 0;
        const line = this.text.slice(lineStart, index);
        const indent = line.match(/^[ \t]*/)[0];
        let next = indent;
        // 見かけ上の // を含む文字列と、実際のコメントを字句で区別する。
        // 文書テストの非表示行では | とその内側の字下げも次行へ引き継ぐ。
        for (let at = line.indexOf('//'); at >= 0; at = line.indexOf('//', at + 2)) {
            const token = this._tokenBefore(lineStart + at + 2);
            if (token?.type !== 'comment' && token?.type !== 'doc-marker') continue;
            const [, marker, spaces] = line.slice(at).match(/^(\/\/(?:[:\/]\|?)?)([ \t]*)/);
            next += marker + (spaces || ' ');
            return { textToInsert: '\n' + next, cursorOffset: next.length + 1 };
        }
        if (line.trimEnd().endsWith(':')) next += '    ';
        return { textToInsert: '\n' + next, cursorOffset: next.length + 1 };
    }

    async toggleComment(selectionStart, selectionEnd) {
        const lineStart = this.text.lastIndexOf('\n', selectionStart - 1) + 1;
        let lineEnd = this.text.indexOf('\n', selectionEnd);
        if (lineEnd === -1) lineEnd = this.text.length;

        const selected = this.text.slice(lineStart, lineEnd);
        const lines = selected.split('\n');
        const allCommented = lines.filter((l) => l.trim() !== '').every((l) => l.trimStart().startsWith('//'));

        const next = lines.map((line) => {
            if (line.trim() === '') return line;
            if (allCommented) return line.replace(/^(\s*)\/\/\s?/, '$1');
            const lead = (line.match(/^\s*/) || [''])[0];
            return `${lead}// ${line.slice(lead.length)}`;
        });

        const newText = this.text.slice(0, lineStart) + next.join('\n') + this.text.slice(lineEnd);
        return { newText, newSelectionStart: selectionStart, newSelectionEnd: selectionEnd };
    }

    async adjustIndentation(selectionStart, selectionEnd, isOutdent) {
        const lines = this.text.split('\n');
        const indentUnit = '    ';
        let cursor = 0;
        let startLine = 0;
        let endLine = lines.length - 1;
        for (let i = 0; i < lines.length; i++) {
            const end = cursor + lines[i].length;
            if (selectionStart >= cursor && selectionStart <= end) startLine = i;
            if (selectionEnd >= cursor && selectionEnd <= end) {
                endLine = i;
                break;
            }
            cursor = end + 1;
        }

        for (let i = startLine; i <= endLine; i++) {
            if (isOutdent) {
                if (lines[i].startsWith(indentUnit)) lines[i] = lines[i].slice(indentUnit.length);
                else lines[i] = lines[i].replace(/^\s{1,4}/, '');
            } else {
                lines[i] = indentUnit + lines[i];
            }
        }

        const newText = lines.join('\n');
        return { newText, newSelectionStart: selectionStart, newSelectionEnd: selectionEnd };
    }

    async getBracketMatch(index) {
        const text = this.text || '';
        const pairs = { '(': ')', '[': ']', '{': '}', ')': '(', ']': '[', '}': '{' };
        const c = text[index];
        if (!pairs[c]) return [];
        const isOpen = c === '(' || c === '[' || c === '{';
        const target = pairs[c];
        let depth = 1;
        for (let i = index + (isOpen ? 1 : -1); i >= 0 && i < text.length; i += isOpen ? 1 : -1) {
            if (text[i] === c) depth++;
            if (text[i] === target) depth--;
            if (depth === 0) {
                return [
                    { startIndex: index, endIndex: index + 1 },
                    { startIndex: i, endIndex: i + 1 },
                ];
            }
        }
        return [];
    }

    getAnalysisSnapshot() {
        return {
            version: this.analysisVersion,
            lex: this.lex,
            parse: this.parse,
            name_resolution: this.resolve,
            semantics: this.semantics,
            update_payload: this.lastUpdatePayload,
        };
    }

    getAst() {
        if (this._canUseAnalysisWorker()) {
            if (!this._hasFreshAnalysis()) return null;
            if (!this.parse?.module && this.pendingStructuralTimer == null
                && this.pendingStructuralIdleCallback == null && this.currentStructuralWorkerRequestId == null) {
                this._scheduleStructuralAnalysis(this.analysisVersion, this.text, this.documentVersion, this.path);
            }
        } else {
            this._ensureStructuralParse();
        }
        return this.parse?.module?.root || null;
    }

    getNameResolution() {
        return this.resolve || null;
    }

    getSemantics() {
        return this.semantics || null;
    }
}

window.NEPLg2LanguageProvider = NEPLg2LanguageProvider;
