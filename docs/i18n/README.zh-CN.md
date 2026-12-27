<p align="center">
  <img src="../icon.png" width="104" height="104" alt="Wisply 图标">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> ·
  <b>简体中文</b> · <a href="README.ja.md">日本語</a>
</p>

Wisply 是给你的 AI 应用（Claude Code、Codex、Cursor 等 13 个应用）用的一个程序。它让 AI 使用你真正的浏览器（带着你的登录状态）
和你电脑上的应用，看到的是几行文字，而不是截图。它还自带了你平时要单独安装插件才能得到的功能：记忆、代码地图、简短的日志、
视频和网页调研。

## 它能替代什么

| 任务 | 通常 | 用 Wisply |
|---|---|---|
| 查看网页并点击 | 一个靠截图的浏览器工具 | `wisply open`、`snap`、`click` |
| 跨会话记住内容 | 一个记忆插件 | `wisply recall`、`remember` |
| 查找代码 | 一个代码地图工具 | `wisply code` |
| 很长的日志 | 一个日志压缩工具 | 自动完成（Headroom） |
| 视频 | 一个视频工具 | `wisply frames` |
| 调研 | 一个调研工具 | `wisply research` |

此外还可以：在手机上回答 Claude 的提问并控制电脑、读取数据库、每次改动后自动重测网页、在整个项目里安全地重命名代码、
用几行文字生成 3D 模型。功能一览（英文）：[docs/features.md](../features.md)。

## 窗口

`wisply ui` 会打开它：项目、笔记、待办、token 用量和 AI 模型的新消息。在 Windows 上，它还能以聊天的形式运行你与 Claude、Codex
等程序的 AI 会话：查看过程、打字或说话、一键回答提问、切换模型，并查看额度用了多少。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../window-dark.png">
  <img src="../window-light.png" width="880" alt="显示 Claude 和 Codex 会话的窗口（示例数据）">
</picture>

## 实测数据

查看一个网页：用截图约 15,850 个 token，用 Wisply 约 440 个（−97%）。一个 14 分钟的视频：约 14,100 对约 518（−96%）。
每个数字都可以自己重测：`wisply bench`、`wisply bench --real`、`wisply bench stack`。完整表格见[英文 README](../../README.md#the-numbers)。

## 快速开始

把本页链接发给你的 AI，说一句“帮我装好”，它会先问你几个点一下就能回答的问题（名字、语言、哪些事可以自己做），其余的全部自动完成。你也可以自己运行适合你系统的那一行：

**Windows，像普通应用一样安装：**下载 [Wisply-Setup.exe](https://github.com/QDHShamiro/Wisply/releases/latest/download/Wisply-Setup.exe) 并打开。完成后窗口会自动打开；以后按 Windows 键输入 *Wisply* 即可。它会自动更新。文件没有付费签名，Windows 可能会询问一次：点“更多信息”，再点“仍要运行”。

**Windows**（PowerShell 或 Git Bash）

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

或者在 Claude Code 里作为插件安装：

```
/plugin marketplace add QDHShamiro/Wisply
/plugin install wisply@wisply
/wisply:setup
```

这个命令会先用可点击的窗口询问你的使用习惯，然后自动完成全部设置。

其他应用：[Install](../../README.md#install)。

## 需要什么

Windows 10/11、macOS 或 Linux · Brave、Chrome、Edge 或 Firefox· 一个支持 MCP 的 AI 应用。不需要 Python、
不需要 Node、不需要账号。

## 安全

银行和支付网站只读，购买、付款、删除按钮需要 `--yes`，网页上隐藏的文字永远不会传给模型。详见 [SECURITY.md](../../SECURITY.md)。

这份翻译是简短版。完整且最新的版本是[英文 README](../../README.md)。许可证：Apache 2.0。
