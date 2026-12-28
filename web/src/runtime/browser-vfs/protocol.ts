/** ホストが選んだ保存領域に接続する。領域名と保存先はゲストへ渡さない。 */
export type BrowserVfsAccess = "read" | "read-write";
export type BrowserVfsConnection = { port: MessagePort; access: BrowserVfsAccess };

// 長さと成功を非負の値で返す。負値の対応は platforms/web/fs と共通である。
export const status = {
    NotFound: -1,
    AlreadyExists: -2,
    IsDirectory: -3,
    NotDirectory: -4,
    DirectoryNotEmpty: -5,
    InvalidPath: -6,
    LimitExceeded: -7,
    InvalidUtf8: -8,
    Storage: -9,
    InvalidOperation: -10,
    PermissionDenied: -11,
    Unsupported: -12,
    Host: -13,
} as const;

export type Request =
    | { type: "read"; path: string }
    | { type: "write"; path: string; data: Uint8Array };

export type Reply =
    | { type: "read"; data: Uint8Array }
    | { type: "status"; code: number }
    | { type: "closed" };
