# Hb2cpcDesk

Hb2cpcDesk 是一个个人用的远程桌面客户端，从 [RustDesk](https://github.com/rustdesk/rustdesk)
1.5.0 分叉而来（基于上游 2026-09-29 的 master）。它保留了 RustDesk 的远控协议、编解码和
连接方式，可以与官方客户端互通；同时针对“自建服务器 + 少量自有电脑”的使用场景做了大幅精简，
重写了界面，并补充了无人值守、自更新和连接诊断等功能。

- 平台：仅 Windows x64 和 Linux x64
- 界面：GPUI（Zed 编辑器的 Rust 界面框架，`personal-lite` 特性），简体中文
- 分发：Windows 为单个便携 EXE（约 12MB），Linux 为 deb 包
- 服务器：默认连接自建的 `hb2cpc.top`（ID/中继），首次运行无需填写

## 与 RustDesk 的主要区别

| 方面 | RustDesk | Hb2cpcDesk |
| --- | --- | --- |
| 支持平台 | Windows、macOS、Linux、Android、iOS、Web | 仅 Windows x64、Linux x64 |
| 界面 | Flutter（旧版为 Sciter） | GPUI 原生绘制，删除了 Flutter 与 Sciter |
| Windows 分发 | 安装包 / 便携版，附带多个运行库文件 | 安装包（装到 `Program Files`）或单文件 EXE（首次运行解包到 `%LOCALAPPDATA%\Hb2cpcDesk`） |
| 服务器 | 默认公共服务器，需手动改为自建 | 内置自建服务器地址与公钥，已保存的设置优先 |
| 被控端后台服务 | 安装程序注册系统服务 | 便携运行，首次打开时询问一次 UAC 安装 SYSTEM 服务 |
| 账号与地址簿 | 支持账号登录、地址簿、设备组 | 关闭；只保留本地最近会话、收藏和备注 |
| 更新 | 官方更新检查 / 自动更新 | 关闭官方更新，改为自己发布的 Ed25519 签名更新 |
| 语言 | 50 多种 | 固定简体中文 |
| 功能范围 | 全部功能 | 关闭打印、摄像头、终端、TCP 隧道、聊天/语音、屏蔽输入（见下文）；隐私屏支持 Windows 和 GNOME Wayland，默认关闭 |

## 改进与新增功能

### 全新的 GPUI 界面

所有窗口改用 GPUI 绘制（`src/gui/`），不再依赖 `sciter.dll` / `libsciter-gtk.so`：

- **主窗口**：本机 ID 与一次性密码大字显示，可一键复制“ID + 密码”，也能粘贴对方发来的
  ID 和密码直接连接；设备区分「设备列表」「收藏」「已发现」，支持拖动排序（带逐帧动画）。
- **设置**：常规、安全、网络三组常用项，连接、画面与性能、音频、录屏收在「高级」里，另有关于页；
  支持浅色/深色/跟随系统、自定义背景图片、默认编解码（自动、VP8、VP9、AV1、H.264、H.265）
  和硬件编解码开关。
- **远控窗口**：默认「适应窗口」显示，工具栏集中在显示、传文件、操作、键盘和全屏几个菜单；
  可按设备切换编解码和画质（清晰优先 / 均衡 / 流畅优先 / 自定义），支持截图和录屏。
- **被控端连接窗口**：紧凑卡片，出现在屏幕右下角，只保留接受 / 拒绝 / 断开（必要时提权），
  接受后自动最小化。
- 主窗口关闭时隐藏到托盘；单实例运行，重复打开只会把已有窗口调到前台。

### 无人值守与部署（Windows）

- **安装包**：`Hb2cpcDesk-win-x64-<版本>-setup.exe` 一键装到 `C:\Program Files\Hb2cpcDesk`，创建桌面和开始菜单快捷方式，可在
  系统设置中卸载。
- **单文件便携**：一个 `Hb2cpcDesk-win-x64-<版本>-portable.exe` 内含主程序、虚拟显示器驱动等全部文件，用 brotli
  压缩打包；启动时校验并按需解包。
- **一次授权，长期可控**：新电脑第一次打开时询问一次 UAC，安装 SYSTEM 后台服务。之后重启、
  锁屏、登录界面和 UAC 画面都能被远程控制，再次打开程序也不会弹 UAC。普通用户只能启动该服务，
  不能停止或删除。托盘「退出」会停止服务，卸载程序会彻底移除它。
- **开机自启**：默认开启，登录后隐藏在托盘，不弹 UAC，避免无人值守电脑卡在提权窗口。
- **Windows PE**：在 PE 环境下自动显示原生的被控窗口（ID、密码、连接状态），使用 GDI 截屏和
  软件编解码；普通 Windows 上可用 `--pe` 预览。
- 已有官方 RustDesk 正式安装时不会安装本程序的服务，避免冲突。

### 连接、诊断与文件传输

- **连接诊断**：远控窗口「操作 → 连接诊断」显示本次是直连还是中继、选择原因、传输协议、
  安全会话状态、延迟、帧率和码率；连接失败时也能导出脱敏的 TXT 报告，方便排查。
- **服务器连通性测试**：点击主窗口右上角的「就绪 / 未就绪」，并行检测 ID 服务器（发送 NAT
  测试请求）和中继服务器，显示解析结果和耗时。
- **会话内传文件**：被控端以服务运行时，远控窗口里直接打开文件传输，复用当前会话的登录，
  不必再次输入密码。
- **只放行本机 RDP**：TCP 隧道整体关闭，但允许转发到被控端自己的 RDP 端口（Windows 读取
  注册表端口；Linux 为 GNOME 远程桌面的 3389/3390），Linux 控制端用 Remmina 或 FreeRDP 打开。
- 兼容官方客户端的服务器配置分享字符串，可直接粘贴导入。

### 画面与性能

- 新设备默认使用自定义画质（100% 比特率、60 fps），并开启自适应码率和硬件编解码。
- 视频采集按固定帧网格调度，睡眠误差不再累积成与屏幕刷新的漂移。
- Linux DRM / Wayland 采集改为跟随画面源的实际帧节奏，修复运动画面重复帧和丢帧、
  DRM 捕获只能到 20～30 fps 的问题。
- Linux 硬件编码在 `h264_vaapi` 可用时额外探测 `hevc_vaapi`，通过验收即提供 H.265，
  并修正 1080 行画面被编码为 1088 行导致对端黑屏的问题。

### 签名自更新

「设置 → 关于 → 更新日志」可查看各版本的改进。「检查更新」从自己的 HTTPS 站点获取 `latest.json`，验证 Ed25519 签名、
文件大小和 SHA-256；每 24 小时最多自动检查一次。发现新版本时弹出提示，同意后自动下载、
替换旧版并重新打开（Linux 需输入密码）。发布流程见 [docs/personal-updates.md](docs/personal-updates.md)。

### 精简与体积

- 删除了 Flutter、Sciter、macOS、iOS、Android、Web 的全部代码，以及上游的 CI、Docker、
  多语言文档、各类打包脚本（Flatpak、AppImage、RPM、MSI 等）。
- 关闭账号、地址簿和设备组，关闭官方更新检查。
- Windows 单文件 EXE 使用 `release-lite` 编译配置（`opt-level = "z"`），约 12MB，
  内含 AV1、VP8/VP9 软件编解码和 FFmpeg 硬件编解码。

## 关闭的功能

为减少暴露面，以下功能在被控端和控制端都已关闭，对应界面入口已隐藏；官方客户端尝试发起
这些连接时会被拒绝：

- 远程打印、摄像头、远程终端、TCP 隧道（本机 RDP 除外）
- 聊天和语音通话
- 屏蔽本地输入
- 账号登录、地址簿、设备组、官方更新

保留：远程桌面、键盘鼠标、剪贴板（含文件复制粘贴）、文件传输、声音、多显示器、虚拟显示器、
远程重启、局域网发现、IP 直连（21118 端口）、提权、会话录制。

## 与原版共存和安全提示

- 内部标识沿用旧值以便升级：服务名仍为 `RustDesk`，内部协议版本与 RustDesk 1.5.0 一致。
  同一台电脑不要同时运行另一套 RustDesk。
- 个人版内置一个所有电脑共用的预设固定密码，便于自用设备之间连接。**知道 ID 的人即可连接，
  对外分发前请在每台电脑的「设置 → 安全 → 固定密码」中修改。**
- 已知限制：使用单文件 EXE 时，后台服务运行的是解包到用户目录下的 EXE（IPC 要求界面和服务使用同一路径），
  同一用户下的其他程序理论上可以替换它。

## 构建

- Windows：在仓库根目录运行 `.\build-personal-lite.ps1`（或双击 `build-personal.cmd`），
  产物为 `build/personal/Hb2cpcDesk-win-x64-<版本>-setup.exe`；加 `-Portable` 同时生成单文件版。需要 Rust、
  Visual Studio 2022 C++、LLVM、vcpkg（`x64-windows-static`）和装有 Brotli 的 Python。
- Linux：在 WSL Ubuntu 22.04 中运行
  `wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh`，
  产物为 `build/personal/Hb2cpcDesk-linux-x64-<版本>.deb`，用 `sudo apt install ./<文件名>` 安装。

环境准备和历史记录见 [docs/personal-build.md](docs/personal-build.md)，服务器域名与更新发布见
[docs/personal-updates.md](docs/personal-updates.md)。

## 目录

- `src/`：客户端与被控服务
  - `src/gui/`：GPUI 界面（主窗口、设置、远控、文件传输、端口转发、被控连接窗口）
  - `src/personal.rs`、`src/personal/`：个人版默认配置、背景图、连通性测试、签名更新
  - `src/pe_host.rs`：Windows PE 被控窗口
  - `src/platform/`：Windows / Linux 平台代码（服务、自启、提权等）
  - `src/server/`：被控端的音视频、剪贴板、输入和网络服务
- `libs/`：屏幕采集（`scrap`）、输入（`enigo`）、剪贴板、虚拟显示器、单文件打包（`portable`）、
  GPUI 封装（`ui_gpui`、`gpui-fast-windows`）等子库；`libs/hbb_common` 为上游子模块
- `res/`：图标、Linux 打包文件和 vcpkg 端口补丁

## 许可证

与 RustDesk 相同，采用 [AGPL-3.0](LICENCE)。界面使用的 GPUI 与 GPUI Kit 为 Apache-2.0 许可。
