// @ts-nocheck
/**
 * Canvas外のDOM要素（ポップアップ、補完リスト、問題パネル）の管理を担当します。
 * エディタの状態に基づいてUIを更新し、UIからのインタラクションをエディタ本体に伝達します。
 */
class EditorDOMUI {
    /**
     * @param {CanvasEditor} editor - 親となるCanvasEditorのインスタンス
     * @param {object} elements - { popup, problemsPanel, completionList } を含むDOM要素のオブジェクト
     */
    constructor(editor, elements) {
        this.editor = editor;
        this.popup = elements.popup;
        this.problemsPanel = elements.problemsPanel;
        this.completionList = elements.completionList;

        this.isCompletionVisible = false;
        this.completionSuggestions = [];
        this.selectedSuggestionIndex = 0;
    }

    showPopup(content, x, y) {
        this.popup.textContent = content;
        this.placePopup(x, y);
    }

    placePopup(x, y) {
        const popup = this.popup;
        popup.classList.remove('hidden');
        popup.style.display = 'block';
        popup.style.left = '0px';
        popup.style.top = '0px';
        const { width, height } = popup.getBoundingClientRect();
        const left = Math.min(x + 10, window.innerWidth - width - 12);
        const top = y + height + 22 <= window.innerHeight ? y + 10 : y - height - 10;
        popup.style.left = `${Math.max(12, left)}px`;
        popup.style.top = `${Math.max(12, top)}px`;
    }

    showDiagnostic(diagnostic, x, y) {
        this.popup.replaceChildren();
        this.appendDiagnostic(this.popup, diagnostic);
        this.placePopup(x, y);
    }

    appendDiagnostic(container, diagnostic) {
        const line = (kind, text) => {
            const row = document.createElement('div');
            row.className = `diagnostic-${kind}`;
            row.textContent = text;
            container.appendChild(row);
        };
        if (diagnostic.code) line('code', `${diagnostic.severity}[${diagnostic.code}]`);
        line('message', diagnostic.message);
        for (const help of diagnostic.helps || []) line('help', `help: ${help}`);
        for (const label of diagnostic.secondary || []) {
            let location = label.location;
            if (label.range) {
                const { row, col } = this.editor.utils.getPosFromIndex(label.range.startIndex, this.editor.lines);
                const column = Array.from(this.editor.lines[row].slice(0, col)).length;
                location = `${row + 1}:${column + 1}`;
            }
            line('related', location ? `${location}  ${label.message}` : label.message);
        }
        for (const note of diagnostic.notes || []) line('note', `note: ${note}`);
    }

    hidePopup() {
        this.popup.classList.add('hidden');
        this.popup.style.display = 'none';
    }

    updateProblemsPanel() {
        if (!this.problemsPanel) return;
        this.problemsPanel.innerHTML = '';
        this.editor.diagnostics.forEach(diag => {
            const { row, col } = this.editor.utils.getPosFromIndex(diag.startIndex, this.editor.lines);
            const li = document.createElement('li');
            li.className = `severity-${diag.severity}`;
            this.appendDiagnostic(li, diag);
            const locationSpan = document.createElement('span');
            locationSpan.className = 'problem-location';
            locationSpan.textContent = `[${row + 1}, ${col + 1}]`;
            li.appendChild(locationSpan);
            li.addEventListener('click', () => {
                this.editor.setCursor(diag.startIndex);
                this.editor.focus();
            });
            this.problemsPanel.appendChild(li);
        });
    }

    getCompletionTypeAbbreviation(type) {
        switch (type) {
            case 'keyword': return 'K';
            case 'snippet': return 'S';
            case 'function': return 'f';
            case 'class': return 'C';
            case 'type': return 'T';
            case 'constant': return 'c';
            case 'namespace': return 'n';
            case 'variable': case 'const': case 'let': case 'var': return 'v';
            default: return '·';
        }
    }

    showCompletion(suggestions) {
        this.completionSuggestions = suggestions;
        this.selectedSuggestionIndex = 0;
        this.isCompletionVisible = true;
        this.completionList.classList.remove('hidden');
        this.completionList.innerHTML = '';
        suggestions.forEach((item, index) => {
            const li = document.createElement('li');
            li.dataset.index = String(index);
            const leftDiv = document.createElement('div');
            leftDiv.className = 'completion-item-left';
            const typeSpan = document.createElement('span');
            typeSpan.className = 'completion-type';
            typeSpan.textContent = this.getCompletionTypeAbbreviation(item.type);
            leftDiv.appendChild(typeSpan);
            const labelSpan = document.createElement('span');
            labelSpan.textContent = item.label;
            leftDiv.appendChild(labelSpan);
            li.appendChild(leftDiv);
            if (item.detail) {
                const detailSpan = document.createElement('span');
                detailSpan.className = 'completion-detail';
                detailSpan.textContent = item.detail;
                li.appendChild(detailSpan);
            }
            if (index === this.selectedSuggestionIndex) {
                li.classList.add('selected');
            }
            li.addEventListener('mousedown', (e) => {
                e.preventDefault();
                this.selectedSuggestionIndex = index;
                this.editor.acceptCompletion();
            });
            this.completionList.appendChild(li);
        });
        this.completionList.style.display = 'block';
        this.editor.updateTextareaPosition();
    }

    hideCompletion() {
        this.editor.completionVersion++;
        if (!this.isCompletionVisible) return;
        this.isCompletionVisible = false;
        this.completionSuggestions = [];
        this.completionList.classList.add('hidden');
        this.completionList.style.display = 'none';
    }

    updateCompletionSelection(direction) {
        if (!this.isCompletionVisible) return;
        const newIndex = this.selectedSuggestionIndex + direction;
        const total = this.completionSuggestions.length;
        if (newIndex < 0 || newIndex >= total) return;

        const items = this.completionList.children;
        items[this.selectedSuggestionIndex].classList.remove('selected');
        this.selectedSuggestionIndex = newIndex;
        items[this.selectedSuggestionIndex].classList.add('selected');
        const selected = items[this.selectedSuggestionIndex];
        const top = selected.offsetTop;
        const bottom = top + selected.offsetHeight;
        const list = this.completionList;
        if (top < list.scrollTop) list.scrollTop = top;
        else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight;
    }
}
