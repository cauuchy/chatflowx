<p align="center">
  <img src="resources/icon.png" alt="ChatFlowX" width="128">
</p>

<h1 align="center">ChatFlowX</h1>

<p align="center">
  生配信アーカイブに弾幕オーバーレイを合成するツール
</p>

<p align="center">
  <img src="resources/screenshot_main.png" alt="メイン画面" width="720">
</p>

<p align="center">
  <img src="resources/screenshot_progress.png" alt="動画処理画面" width="720">
</p>

## 概要

ChatFlowX は、生配信アーカイブとチャットログを取得し、ニコニコ動画風の弾幕オーバーレイを動画に合成する Windows 向けデスクトップアプリケーションです。

動画ダウンロード・チャット取得・コメント描画・合成処理までを一括で実行できます。

## プロジェクト構成

```
chatflowx/
├── crates/
│   └── chat-transformer-core/   # コアライブラリ（Rust）
│       └── src/
│           ├── chat/            # レイアウト・オーバーレイ描画
│           ├── chat_log/        # チャットログ取得・デシリアライズ
│           ├── composite.rs     # FFmpeg 合成
│           ├── config.rs        # 設定の読み書き
│           ├── emoji/           # 絵文字レジストリ
│           ├── emote/           # エモートレジストリ
│           ├── job/             # パイプライン orchestration
│           ├── oauth.rs         # OAuth トークン処理
│           ├── trim.rs          # トリミング検証
│           ├── url.rs           # VOD URL / ID 解析
│           └── video/           # 動画取得
├── ui/                          # Tauri デスクトップアプリ
│   ├── src/                     # React フロントエンド
│   │   ├── components/          # UI コンポーネント
│   │   └── lib/                 # Tauri IPC ラッパー
│   └── src-tauri/               # Tauri バックエンド（Rust）
│       └── src/
│           ├── commands.rs      # IPC コマンド
│           ├── job_runner.rs    # ジョブ実行・進捗通知
│           └── state.rs         # アプリ状態・設定管理
├── resources/                   # アイコン・スクリーンショット
└── Cargo.toml                   # Rust ワークスペース定義
```

## 開発

### 技術スタック

| レイヤー | 技術 |
|----------|------|
| デスクトップシェル | Tauri 2 |
| フロントエンド | React 19, TypeScript, Vite |
| コア処理 | Rust（Skia, reqwest, tokio） |
| 動画処理 | FFmpeg |

### 開発環境

- **OS**: Windows 10 / 11（現時点）
- **Rust**: 1.70 以降（edition 2021）
- **Node.js**: 18 以降推奨
- **FFmpeg**: `ffmpeg.exe` / `ffprobe.exe`

### 環境構築

```powershell
git clone <repository-url>
cd chatflowx

cd ui
npm install
```

### テスト

```powershell
cargo test

# フロントエンド
cd ui
npm test
```

### ビルド

```powershell
cd ui
npm run tauri build
```

出力先： `ui/src-tauri/target/release/bundle/`

## ライセンス

MIT License
