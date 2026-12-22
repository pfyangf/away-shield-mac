<div align="center">

<img src="docs/images/app-icon.png" alt="Away Shield 应用图标" width="112" height="112">

# Away Shield Mac

<img alt="版本 0.1.2" src="https://img.shields.io/badge/version-0.1.2-blue">
<img alt="平台 macOS 11+" src="https://img.shields.io/badge/macOS-11%2B-lightgrey">
<img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB">
<img alt="Universal 通用二进制" src="https://img.shields.io/badge/Apple%20silicon%20%2B%20Intel-universal-black">

**离开电脑时锁定屏幕，后台任务继续运行；回来后用应用密码或 Touch ID 解锁。**

基于 [Tauri 2](https://tauri.app/) 构建的自用 Mac 锁屏应用

[功能](#features) · [安装](#install) · [自动更新](#updates) · [AI 编程工具快速接入](#ai) · [本地开发](#development) · [相关文档](#docs)

</div>

> [!NOTE]
> Away Shield 是应用层的锁屏遮罩，不是 macOS 系统锁屏，也不替代系统登录密码。

<a id="features"></a>

## ✨ 功能

| 功能 | 说明 |
| --- | --- |
| 🔒 锁定屏幕 | 锁定后每块显示器都会被全屏遮罩覆盖。可以从菜单栏菜单、全局快捷键触发锁定；还没设置应用密码时，会先打开设置让你设置密码。 |
| ⌨️ 全局快捷键 | 默认 ⇧⌘L。可以在「通用」里点击「锁定快捷键」重新录制，新组合需包含至少一个修饰键（⌘、⌥、⌃、⇧）。 |
| 🔑 应用密码解锁 | 应用密码独立于 macOS 登录密码，至少 4 位，只以 Argon2id 加密哈希保存在本机。忘记密码时有恢复方式。 |
| 👆 Touch ID 解锁 | 在带 Touch ID 的 Mac 上可开启，在锁屏上轻触指纹解锁。Touch ID 不可用时，始终可以用应用密码解锁。 |
| 🧭 菜单栏 | 菜单栏图标的菜单可以锁定屏幕、切换锁屏外观、保持唤醒、保持屏幕常亮、简洁锁屏、锁屏显示 AI 任务状态，也可以打开设置或退出。左键点击图标：未锁定时打开设置，已锁定时回到锁屏。可以在「通用」里关闭「菜单栏图标」。 |
| 🎨 外观与锁屏内容 | 五种锁屏外观：午夜山脊、琥珀暮光、青瓷微澜、磨砂玻璃、透明；每种都可以调节程度（磨砂程度或桌面透明度）。另有「简洁锁屏」「显示 AI 任务状态」「隐藏任务标题」。 |
| 🤖 AI 任务状态卡 | 开启「显示 AI 任务状态」后，锁定时主显示器的锁屏会以卡片按工具汇总 AI 编程任务的状态，详见 [AI 编程工具快速接入](#ai)。 |
| ⚡️ 电源 | 「保持唤醒」在接上电源时阻止 Mac 空闲休眠，让后台任务继续运行；「保持屏幕常亮」方便随时查看进度。使用电池时（或无法判断电源来源时）这两项不生效，Mac 可以正常睡眠。合盖与手动睡眠仍由 macOS 管理。 |
| 🚀 登录时启动 | 可以在「通用」里开启「登录时启动」。 |
| 🔄 软件更新 | 在「通用 → 软件更新」里手动检查更新，发现新版本后可下载、安装并重启。 |

<details>
<summary><strong>锁定期间的输入拦截与退出限制</strong></summary>

锁定期间，应用会尝试拦截键鼠输入，避免操作落到后方桌面；这需要在「系统设置 → 隐私与安全性 → 辅助功能」中允许 Away Shield。没有这项权限时锁屏仍然生效，但如果遮罩失去焦点，输入可能传到后方应用。锁定期间不能退出应用，需要先解锁。

</details>

<a id="install"></a>

## 📦 安装

### 系统要求

- macOS 11.0 或更高版本（见 `src-tauri/tauri.conf.json` 的 `minimumSystemVersion`）。
- 发布包是 universal 通用二进制，Apple silicon 和 Intel Mac 都可以运行。

### 从 Release 安装

1. 打开 [GitHub Releases](https://github.com/pfyangf/away-shield-mac/releases)，下载最新版本的 `.dmg`（例如 `Away.Shield_0.1.1_universal.dmg`）。
2. 打开 `.dmg`，按磁盘映像里的提示安装 **Away Shield**。
3. 首次打开时，如果被 macOS 拦截，按下一节手动允许。

> [!NOTE]
> 已发布的版本都在 [GitHub Releases](https://github.com/pfyangf/away-shield-mac/releases)，下载最新版本的 `.dmg` 即可。

### 首次打开被 Gatekeeper 拦截

应用**没有 Apple Developer ID 签名，也没有公证**，首次打开时 macOS 可能提示无法打开。按 Apple 官方说明手动允许：

1. 打开 Apple 菜单 →「系统设置」，在侧边栏点击「隐私与安全性」（可能需要向下滚动）。
2. 在「安全性」部分，点击被拦截应用旁边的「打开」按钮。
3. 点击「仍要打开」（Open Anyway）。这个按钮只在你尝试打开该应用后的大约一小时内出现。
4. 输入登录密码，点击「好」。

之后这个应用会被保存为例外，可以像其他应用一样双击打开。参考：[Apple 支持：打开来自未知开发者的 Mac 应用](https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unknown-developer-mh40616/mac)。

<a id="updates"></a>

## 🔄 自动更新

- 更新入口在设置的「通用 → 软件更新」：点击「检查更新」，发现新版本后点击「下载并安装」，安装完成后应用会自动重启。启动时不会自动检查更新。
- 更新信息来自 GitHub Release 的 `latest.json`：
  `https://github.com/pfyangf/away-shield-mac/releases/latest/download/latest.json`

  它指向最新发布的 Release。
- 更新包会用应用内置的更新公钥校验签名。这个签名只用于更新校验，和 Apple 代码签名是两回事：应用本身仍然没有 Apple 签名和公证。
- 已发布的 v0.1.0 和 v0.1.1 都带有自动更新功能。只有在加入自动更新之前构建的 0.1.0 安装包里没有这项功能；如果安装的是那种旧构建，需要先手动安装一次带更新功能的版本。之后发布的版本号需要高于已安装的版本，客户端才会提示更新。
- 如果检查更新时读不到 `latest.json` 或网络出错，会提示检查更新失败，不影响应用正常使用。

发布带更新签名版本的方法（版本号、tag、Release 产物）见 [docs/release-updates.md](docs/release-updates.md)。

<a id="ai"></a>

## 🤖 AI 编程工具快速接入

支持五个单独列出的工具：**Claude Code、Codex、Cursor、Orca、Qoder**；没有单独列出的工具可以使用 **其他工具**。

### 用法

在设置的「AI 编程工具 → 快速接入」里，点击对应工具的「复制接入说明」，粘贴给该工具。工具会自己备份原有配置、追加 Away Shield 的 hooks，并在运行时把任务状态写到本机：

- 每个工具写自己的文件 `~/.away-shield/agents/<tool>.json`，不写共享快照 `~/.away-shield/ai-status.json`。
- 状态只有 `waiting`、`running`、`done` 三种。
- 只读写本机文件，不开放端口。

| 入口 | 说明 |
| --- | --- |
| Claude Code / Codex / Cursor / Qoder | 各自的接入说明会配置该工具自己的 hooks，状态写到 `~/.away-shield/agents/` 下以工具 id 命名的文件。 |
| Orca | Orca 是多个 AI 编程工具的宿主。接入说明让 Orca 里实际运行的工具配置自己的 hooks，任务状态写到那个工具自己的文件；另外写一个接入记录 `~/.away-shield/agents/orca.json`，让设置里的「已接入的工具」显示 Orca。这个记录的 `tasks` 为空，不会在锁屏上多出一张 Orca 任务卡。 |
| 其他工具 | 通用接入说明。工具自己选一个简短的 tool id，在 `name` 里写自己的名称，状态写到 `~/.away-shield/agents/<tool>.json`。如果它是 Orca 这类宿主，就配置里面实际运行的工具，并用那个工具的名称；无法确定该改哪个配置时，会先停下来询问。 |

### 已接入的工具

「AI 编程工具」页里的「已接入的工具」列出已经写过状态文件的工具，包括通过「其他工具」接入的自定义工具；还没有工具接入时显示「还没有已接入的工具」。状态文件存在就算已接入，即使里面没有任务，或者超过 2 小时没有更新。

### 锁屏上的任务卡片

在「外观」或「AI 编程工具」里开启「显示 AI 任务状态」（菜单栏菜单里叫「锁屏显示 AI 任务状态」）后，锁定时主显示器的锁屏会以卡片按工具显示这些任务；可以开启「隐藏任务标题」只显示状态。

每个工具的显示规则：

- 标题行按工具用彩色计数标记分别显示**等待**、**进行中**、**已完成**的条数（标记里只有圆点和数字，为 0 的不显示）。
- 等待和进行中的会话先列等待、再列进行中，每个工具合计最多列出 **3 条**，其余合并为一行「另有 N 条未列出」。
- 已完成的会话收成一行「已完成 N 条」。只有恰好 1 条已完成、并且没有等待或进行中的会话时，才单独显示那一条。

超过 2 小时没有更新的分组不会显示在锁屏上。

- 各工具的接入 prompt：[docs/ai-quick-prompts.md](docs/ai-quick-prompts.md)
- 状态文件格式与约定：[docs/ai-status-contract.md](docs/ai-status-contract.md)

<a id="development"></a>

## 🛠 本地开发

### 环境

| 依赖 | 版本 | 依据 |
| --- | --- | --- |
| Node.js | Vite 7 要求 `^20.19.0 \|\| >=22.12.0` | `package-lock.json` 中 vite 的 `engines`；CI 使用 Node.js 22 |
| Rust | 1.77.2 或更高 | `src-tauri/Cargo.toml` 的 `rust-version`；CI 使用 stable |
| Xcode Command Line Tools | macOS 编译 Rust 原生代码所需 | — |

### 启动开发模式

```sh
git clone https://github.com/pfyangf/away-shield-mac.git
cd away-shield-mac
npm ci
npm run tauri dev
```

`npm run tauri dev` 会先启动 Vite 开发服务器（端口 1420），再编译 Rust 并打开设置窗口。首次编译 Rust 会比较慢。

> [!TIP]
> 只想在浏览器里看界面时，可以运行 `npm run dev`，然后打开 `http://localhost:1420`。这只是前端预览，锁定、Touch ID 等依赖后端的功能不可用。

### 构建

```sh
# 构建当前 Mac 架构的 .app 和 .dmg
npm run tauri build

# 与 CI 相同：构建 universal 通用包，跳过签名
npm run tauri -- build --target universal-apple-darwin --bundles app,dmg --no-sign
```

产物位置：

| 构建方式 | `.app` | `.dmg` |
| --- | --- | --- |
| 当前架构 | `src-tauri/target/release/bundle/macos/` | `src-tauri/target/release/bundle/dmg/` |
| universal | `src-tauri/target/universal-apple-darwin/release/bundle/macos/` | `src-tauri/target/universal-apple-darwin/release/bundle/dmg/` |

> [!NOTE]
> Tauri CLI 2.x 的 `--no-sign` 会同时跳过更新包签名，所以上面的 CI 构建命令不会生成更新签名。需要生成带更新签名的发布包时，按 [docs/release-updates.md](docs/release-updates.md) 操作。

### 检查

```sh
npm run typecheck
cd src-tauri && cargo test
```

<a id="docs"></a>

## 📚 相关文档

- [docs/release-updates.md](docs/release-updates.md)：发布带更新签名的版本
- [docs/ai-quick-prompts.md](docs/ai-quick-prompts.md)：AI 编程工具快速接入 prompt（含「通用」段）
- [docs/ai-status-contract.md](docs/ai-status-contract.md)：AI 任务状态文件约定与「已接入的工具」列表
