<p align="center">
  <img src="../icon.png" width="104" height="104" alt="Wisply のアイコン">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> ·
  <a href="README.zh-CN.md">简体中文</a> · <b>日本語</b>
</p>

Wisply は AI アプリ（Claude Code、Codex、Cursor など 13 のアプリ）のためのひとつのプログラムです。AI はあなたの本物の
ブラウザ（ログインしたまま）とパソコンのアプリを、スクリーンショットではなく数行のテキストとして使えます。さらに、
ふだんは別々のプラグインで入れるもの、つまり記憶、コードマップ、短いログ、動画、ウェブ調査も入っています。

## 置き換えるもの

| 作業 | ふつうは | Wisply なら |
|---|---|---|
| ウェブページを見てクリックする | スクリーンショットを使うブラウザツール | `wisply open`、`snap`、`click` |
| セッションをまたいで覚える | 記憶プラグイン | `wisply recall`、`remember` |
| コードを探す | コードマップツール | `wisply code` |
| 長いログ | ログ圧縮ツール | 自動（Headroom） |
| 動画 | 動画ツール | `wisply frames` |
| 調査 | 調査ツール | `wisply research` |

ほかにも、スマホから Claude の質問に答えて PC を操作する、データベースを読む、変更のたびにページを自動でテストする、
プロジェクト全体で安全に名前を変える、数行のテキストから 3D モデルを作る、といったことができます。
一覧（英語）：[docs/features.md](../features.md)。

## ウィンドウ

`wisply ui` で開きます。プロジェクト、メモ、ToDo、トークン使用量、AI モデルの新着情報が見られます。Windows では、Claude や Codex
などの AI セッションもチャットとして動かせます。経過を読む、文字や声で送る、質問にクリックで答える、モデルを切り替える、
上限をどれだけ使ったかを見る、といったことができます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../window-dark.png">
  <img src="../window-light.png" width="880" alt="Claude と Codex のセッションを表示したウィンドウ（サンプルデータ）">
</picture>

## 計測結果

ページを見る：スクリーンショットで約 15,850 トークン、Wisply で約 440（−97%）。14 分の動画：約 14,100 対 約 518（−96%）。
どの数字も自分で計り直せます：`wisply bench`、`wisply bench --real`、`wisply bench stack`。表はすべて
[英語の README](../../README.md#the-numbers) にあります。

## クイックスタート

このページのリンクを AI に渡して「セットアップして」と頼むだけです。AI がクリックで答えられる質問をいくつかして（名前、言語、AI だけで進めてよいこと）、残りはすべて自動で行います。お使いのシステム用の 1 行を自分で実行してもかまいません：

**Windows（普通のアプリとして）**：[Wisply-Setup.exe](https://github.com/QDHShamiro/Wisply/releases/latest/download/Wisply-Setup.exe) をダウンロードして開きます。終わるとウィンドウが開きます。次からは Windows キーを押して「Wisply」と入力するだけです。更新は自動です。有料の署名がないため、Windows が一度確認することがあります。その場合は「詳細情報」→「実行」を選んでください。

**Windows**（PowerShell または Git Bash）

```
curl.exe -fsSLO https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply.exe; ./wisply.exe setup
```

**macOS**

```
curl -fsSLo wisply https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-macos && chmod +x wisply && ./wisply setup
```

**Linux**

```
curl -fsSLo wisply "https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-linux-$(uname -m | sed 's/x86_64/x64/;s/aarch64/arm64/')" && chmod +x wisply && ./wisply setup
```

または Claude Code のプラグインとして：

```
/plugin marketplace add QDHShamiro/Wisply
/plugin install wisply@wisply
/wisply:setup
```

このコマンドは、まずクリックで答えられる画面で使い方の好みを聞き、そのあとすべてを自動で設定します。

ほかのアプリ：[Install](../../README.md#install)。

## 必要なもの

Windows 10/11、macOS または Linux · Brave、Chrome、Edge または Firefox· MCP に対応した AI アプリ。
Python も Node もアカウントもいりません。

## 安全

銀行と支払いのサイトは読むだけ、購入・支払い・削除のボタンには `--yes` が必要で、ページの隠れたテキストはモデルに
届きません。詳しくは [SECURITY.md](../../SECURITY.md)。

この翻訳は短い版です。完全で最新の版は[英語の README](../../README.md) です。ライセンス：Apache 2.0。
