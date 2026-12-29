# Web プレビューの文字描画

## ベクターフォントと画素合成

[星空観察会の案内](../../examples/gui_vertical_text.nepl)は横書きと縦書きを同じ画面に配置する。文字列と整数の両方を `text` に渡せる。方向を省略すると横書きとなる。`GuiWritingMode::VerticalRl` では上から下へ進み、改行すると左の列へ移る。

[Web 用の描画プログラム](../../web/gui/font-preview.nepl)は同梱書体の輪郭から字形を生成する。描画位置、対応する文字と書字方向の制約は[描画仕様](gui_font_rendering_spec.md#web-プレビューのベクターフォント描画)を参照する。[ホスト](../../web/src/gui-font/raster.ts)は未描画の文字列をフレームごとにまとめて渡し、書体ごとに最大 128 件、合計 4 MiB までの被覆率を保持する。色だけを変更するときは同じ被覆率を再利用する。

[画素合成](../../web/src/gui-preview/bitmap-rasterizer.ts)では、1 画素内の 4 標本のうち字形に含まれる標本数を復元する。この数に文字色のアルファ値を掛けて 4 で割り、端数を切り捨てる。[標準ライブラリの合成規則](../../stdlib/alloc/gui/render2d/composite.nepl)と同じ順序で演算し、透明な背景でも色を保持する。表示には `putImageData` を使う。

## 現行の検査と計測

リポジトリのルートで次のコマンドを実行する。Trunk が描画用 Wasm と TypeScript の出力を用意する。

```sh
trunk build
node --test nodesrc/test_gui_bitmap_text.cts nodesrc/test_web_gui_font_host.mts
node nodesrc/test_gui_font_pixels.js
node nodesrc/bench_gui_text.cts
```

[計測プログラム](../../nodesrc/bench_gui_text.cts)は Node.js 上で、書体の読み込み、初回の描画、被覆率の再利用、画素の合成を分けて測定する。反復時の値は予備実行 10 回に続く 61 回の中央値と 95 パーセンタイルである。Canvas への転送とディスプレイの更新は測定範囲に含まない。

## 旧ビットマップ描画の測定記録

次の表は、固定の 5×7 字形を拡大していた [2026 年 12 月 25 日の描画器](https://github.com/neknaj/NEPLg2/blob/49353a078/web/src/gui-preview/bitmap-rasterizer.ts)の測定結果である。現行のベクターフォント描画には適用できない。

2026 年 12 月 25 日に Windows の Headless Chrome 159 で、1920×1080 の Canvas に 1 行 160 字、75 行の英数字と記号を描画した。文字の高さは 14 px、描画倍率は 1、背景と文字は不透明である。各処理を 6 回実行した後、続く 41 回を計測した。比較元は `c474dd2f8` である。

| 計測範囲 | 変更前の中央値 | 変更後の中央値 | 変更後の 95 パーセンタイル |
|---|---:|---:|---:|
| 文字を画素に変換 | 12.6 ms | 1.3 ms | 3.5 ms |
| 生成済み画像を Canvas に転送 | 0.8 ms | 0.6 ms | 0.9 ms |
| 背景の初期化から `putImageData` の呼び出し完了まで | 40.5 ms | 4.7 ms | 6.7 ms |

各行を独立に測定した。Canvas のコンテキストは `willReadFrequently: true` で作成し、描画後に全画素の一致を確認した。表示装置の走査やブラウザの画面合成に要する時間は含まない。この測定だけでは別の環境でのフレームレートを保証できない。
