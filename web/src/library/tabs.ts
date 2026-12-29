import type { EditorView } from '../editor-core/browser-adapter.js';

export interface Tab {
    view?: EditorView;
    path: string;
    content: string;
    isPermanent: boolean;
    isEditable: boolean;
    zoom: number;
}

export interface TabSnapshot {
    path: string;
}

export interface TabDragInfo {
    path: string;
    index: number;
    tab: Tab;
    event: DragEvent;
}

export class TabManager {
    tabs: Tab[] = [];
    activeTabIndex = -1;
    private lastBarWidth = 0;
    private readonly previews = new Map<string, EditorView>();
    container: HTMLElement;
    editor: any;
    vfs: any;
    onStateChange: (() => void) | null;
    onActiveTabChange: ((tab: Tab | null) => void) | null;
    onTabDragStart: ((info: TabDragInfo) => void) | null;

    constructor(
        container: HTMLElement,
        editor: any,
        vfs: any,
        options: {
            onStateChange?: (() => void) | null;
            onActiveTabChange?: ((tab: Tab | null) => void) | null;
            onTabDragStart?: ((info: TabDragInfo) => void) | null;
        } = {},
    ) {
        this.container = container;
        this.editor = editor;
        this.vfs = vfs;
        this.onStateChange = options.onStateChange || null;
        this.onActiveTabChange = options.onActiveTabChange || null;
        this.onTabDragStart = options.onTabDragStart || null;
    }

    normalizeText(text: string): string {
        return String(text ?? '').replace(/\r\n?/g, '\n');
    }

    notifyStateChange() {
        if (this.onStateChange) {
            this.onStateChange();
        }
    }

    getTabSnapshot(): { paths: string[]; activePath: string | null; pathZooms: Record<string, number> } {
        return {
            paths: this.tabs.map((tab) => tab.path),
            activePath: this.activeTab?.path || null,
            pathZooms: Object.fromEntries(this.tabs.map((tab) => [tab.path, tab.zoom])),
        };
    }

    exportTabs(): Tab[] {
        this.saveCurrentTab();
        return this.tabs.map((tab) => ({ ...tab }));
    }

    replaceEditorDocument(path: string | null, content: string, isEditable: boolean) {
        if (typeof this.editor.replaceDocument === 'function') {
            this.editor.replaceDocument({
                path,
                text: content,
                editable: isEditable,
            });
            return;
        }
        if (typeof this.editor.setEditable === 'function') {
            this.editor.setEditable(isEditable);
        }
        if (typeof this.editor.setPath === 'function') {
            this.editor.setPath(path);
        } else {
            this.editor.path = path;
        }
        this.editor.setText(content);
    }

    restoreTabs(paths: string[], activePath: string | null = null, pathZooms: Record<string, number> = {}) {
        this.tabs = [];
        this.activeTabIndex = -1;
        for (const path of paths) {
            if (!this.vfs.exists(path)) {
                continue;
            }
            const newContent = this.vfs.readFile(path);
            const contentStr = typeof newContent === 'string' ? this.normalizeText(newContent) : 'Binary file...';
            this.tabs.push({
                path,
                content: contentStr,
                isPermanent: true,
                isEditable: this.vfs.isEditable(path),
                zoom: Number.isFinite(pathZooms[path]) ? Number(pathZooms[path]) : 1,
            });
        }
        if (this.tabs.length === 0) {
            this.replaceEditorDocument(null, '', false);
            this.render();
            this.notifyStateChange();
            if (this.onActiveTabChange) {
                this.onActiveTabChange(null);
            }
            return;
        }
        const index = activePath ? this.tabs.findIndex((tab) => tab.path === activePath) : 0;
        this.setActiveTab(index >= 0 ? index : 0, { focusEditor: false, persistCurrent: false });
    }

    openFile(path: string) {
        const index = this.tabs.findIndex((tab) => tab.path === path);
        if (index !== -1) {
            this.setActiveTab(index);
            return;
        }

        const newContent = this.vfs.readFile(path);
        const contentStr = typeof newContent === 'string' ? this.normalizeText(newContent) : 'Binary file...';
        const isEditable = this.vfs.isEditable(path);

        if (this.activeTabIndex >= 0) {
            const currentTab = this.tabs[this.activeTabIndex];
            if (!currentTab.isPermanent) {
                const currentEditorText = this.normalizeText(typeof this.editor.getText === 'function' ? this.editor.getText() : this.editor.text);
                if (currentEditorText === currentTab.content) {
                    const preview = this.editor.captureView?.();
                    if (preview) {
                        this.previews.set(currentTab.path, preview);
                        if (this.previews.size > 16) this.previews.delete(this.previews.keys().next().value!);
                    }
                    currentTab.view = this.previews.get(path);
                    this.previews.delete(path);
                    currentTab.path = path;
                    currentTab.content = contentStr;
                    currentTab.isPermanent = false;
                    currentTab.isEditable = isEditable;
                    currentTab.zoom = 1;
                    this.setActiveTab(this.activeTabIndex, { focusEditor: true, persistCurrent: false });
                    return;
                }
            }
        }

        this.tabs.push({ path, content: contentStr, isPermanent: false, isEditable, zoom: 1, view: this.previews.get(path) });
        this.previews.delete(path);
        this.setActiveTab(this.tabs.length - 1);
    }

    saveCurrentTab() {
        if (this.activeTabIndex < 0) {
            return;
        }
        const currentTab = this.tabs[this.activeTabIndex];
        if (!currentTab) return;
        currentTab.view = this.editor.captureView?.();
        if (!currentTab.isEditable) {
            return;
        }
        const text = this.normalizeText(typeof this.editor.getText === 'function' ? this.editor.getText() : this.editor.text);
        if (text !== currentTab.content) {
            currentTab.content = text;
            currentTab.isPermanent = true;
            this.vfs.writeFile(currentTab.path, currentTab.content);
            this.notifyStateChange();
        }
    }

    createDetachedPlaceholder() {
        this.replaceEditorDocument(null, '', false);
        if (this.onActiveTabChange) {
            this.onActiveTabChange(null);
        }
    }

    setActiveTab(index: number, options: { focusEditor?: boolean; persistCurrent?: boolean } = {}) {
        if (index < 0 || index >= this.tabs.length) {
            return;
        }
        const shouldPersistCurrent = options.persistCurrent !== false;
        if (shouldPersistCurrent && this.activeTabIndex === index) {
            if (options.focusEditor !== false) this.editor.focus?.();
            return;
        }
        if (shouldPersistCurrent && this.activeTabIndex >= 0) {
            this.saveCurrentTab();
        }
        this.activeTabIndex = index;
        const tab = this.tabs[index];
        this.replaceEditorDocument(tab.path, tab.content, tab.isEditable);
        this.render();
        this.notifyStateChange();
        if (this.onActiveTabChange) {
            this.onActiveTabChange(tab);
        }
        if (tab.view) this.editor.restoreView?.(tab.view);
        if (options.focusEditor !== false && typeof this.editor.focus === 'function') {
            this.editor.focus();
        }
    }

    closeTab(index: number, e?: Event) {
        if (e) {
            e.stopPropagation();
        }
        if (index < 0 || index >= this.tabs.length) {
            return;
        }
        this.tabs.splice(index, 1);
        if (this.activeTabIndex === index) {
            this.activeTabIndex = this.tabs.length > 0 ? Math.max(0, index - 1) : -1;
            if (this.activeTabIndex >= 0) {
                this.setActiveTab(this.activeTabIndex, { focusEditor: false, persistCurrent: false });
            } else {
                this.replaceEditorDocument(null, '', false);
                if (this.onActiveTabChange) {
                    this.onActiveTabChange(null);
                }
            }
        } else if (this.activeTabIndex > index) {
            this.activeTabIndex -= 1;
        }
        this.render();
        this.notifyStateChange();
    }

    detachTabByPath(path: string): Tab | null {
        const index = this.tabs.findIndex((tab) => tab.path === path);
        if (index < 0) {
            return null;
        }
        if (index === this.activeTabIndex) {
            this.saveCurrentTab();
        }
        const [tab] = this.tabs.splice(index, 1);
        if (this.activeTabIndex === index) {
            this.activeTabIndex = this.tabs.length > 0 ? Math.max(0, index - 1) : -1;
            if (this.activeTabIndex >= 0) {
                this.setActiveTab(this.activeTabIndex, { focusEditor: false, persistCurrent: false });
            } else {
                this.createDetachedPlaceholder();
            }
        } else if (this.activeTabIndex > index) {
            this.activeTabIndex -= 1;
        }
        this.render();
        this.notifyStateChange();
        return { ...tab };
    }

    attachTab(tab: Tab, options: { activate?: boolean; focusEditor?: boolean } = {}) {
        this.saveCurrentTab();
        const normalizedTab: Tab = {
            ...tab,
            content: this.normalizeText(tab.content),
            zoom: Number.isFinite(tab.zoom) ? Number(tab.zoom) : 1,
        };
        const existingIndex = this.tabs.findIndex((item) => item.path === normalizedTab.path);
        if (existingIndex >= 0) {
            this.tabs[existingIndex] = normalizedTab;
        } else {
            this.tabs.push(normalizedTab);
        }
        const nextIndex = existingIndex >= 0 ? existingIndex : this.tabs.length - 1;
        if (options.activate !== false) {
            this.setActiveTab(nextIndex, { focusEditor: options.focusEditor !== false, persistCurrent: false });
        } else {
            this.render();
            this.notifyStateChange();
        }
    }

    mergeFrom(other: TabManager) {
        const sourceTabs = other.exportTabs();
        const targetPaths = new Set(this.tabs.map((tab) => tab.path));
        for (const tab of sourceTabs) {
            if (!targetPaths.has(tab.path)) {
                this.tabs.push({
                    ...tab,
                    content: this.normalizeText(tab.content),
                    zoom: Number.isFinite(tab.zoom) ? Number(tab.zoom) : 1,
                });
            }
        }
        if (this.activeTabIndex < 0 && this.tabs.length > 0) {
            this.activeTabIndex = 0;
        }
        this.render();
        this.notifyStateChange();
    }

    render() {
        const left = this.container.scrollLeft;
        this.container.innerHTML = '';
        this.tabs.forEach((tab, index) => {
            const el = document.createElement('div');
            el.className = `tab ${index === this.activeTabIndex ? 'active' : ''} ${!tab.isPermanent ? 'provisional' : ''} ${!tab.isEditable ? 'readonly' : ''}`;
            el.draggable = true;

            const title = document.createElement('span');
            title.className = 'tab-title';
            title.textContent = `${!tab.isEditable ? '[ro] ' : ''}${tab.path.split('/').pop() || tab.path}`;

            const close = document.createElement('span');
            close.className = 'tab-close';
            close.textContent = 'x';
            close.onclick = (event) => this.closeTab(index, event);

            el.appendChild(title);
            el.appendChild(close);
            el.onclick = () => this.setActiveTab(index);
            el.addEventListener('dragstart', (event) => {
                el.classList.add('dragging');
                if (this.onTabDragStart) {
                    this.onTabDragStart({ path: tab.path, index, tab: { ...tab }, event });
                }
            });
            el.addEventListener('dragend', () => {
                el.classList.remove('dragging');
            });
            this.container.appendChild(el);
        });
        this.container.scrollLeft = left;
        this.revealActiveTab();
    }

    resize() {
        if (this.container.clientWidth !== this.lastBarWidth) this.revealActiveTab();
    }

    private revealActiveTab() {
        const width = this.container.clientWidth;
        this.lastBarWidth = width;
        const active = this.container.children?.[this.activeTabIndex] as HTMLElement | undefined;
        if (!active || !width) return;
        const left = this.container.scrollLeft;
        const right = active.offsetLeft + active.offsetWidth;
        if (active.offsetLeft < left) this.container.scrollLeft = active.offsetLeft;
        else if (right > left + width) this.container.scrollLeft = right - width;
    }

    get activeTab(): Tab | null {
        return this.activeTabIndex >= 0 ? this.tabs[this.activeTabIndex] : null;
    }

    getActiveZoom(): number {
        return this.activeTab?.zoom ?? 1;
    }

    setActiveZoom(zoom: number) {
        if (!this.activeTab) {
            return;
        }
        this.activeTab.zoom = zoom;
        this.notifyStateChange();
        if (this.onActiveTabChange) {
            this.onActiveTabChange(this.activeTab);
        }
    }
}
