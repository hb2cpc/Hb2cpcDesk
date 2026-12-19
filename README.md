# Hb2cpcDesk

个人用的远程桌面软件，从 [RustDesk](https://github.com/rustdesk/rustdesk) 1.5.0 分叉而来，可以与官方客户端
互相连接。它面向“自建服务器 + 少量自有电脑”的场景：重写了界面，精简了功能，并加强了无人值守。

- 当前版本：1.0（[更新日志](res/personal/changelog.md)）
- 平台：仅 Windows x64 和 Linux x64，界面为简体中文
- 服务器：默认连接自建的 `hb2cpc.top`，首次运行无需填写，可在设置里修改

## 安装

| 文件 | 说明 |
| --- | --- |
| `Hb2cpcDesk-win-x64-<版本>-setup.exe` | Windows 安装包，约 12MB，装到 `C:\Program Files\Hb2cpcDesk`，可在系统设置中卸载 |
| `Hb2cpcDesk-win-x64-<版本>-portable.exe` | Windows 单文件版，免安装，也可用于 Windows PE |
| `Hb2cpcDesk-linux-x64-<版本>.deb` | Linux，用 `sudo apt install ./<文件名>` 安装 |

> **安全提示：** 程序内置一个所有电脑共用的预设固定密码，**知道 ID 的人即可连接**。分发给别人使用前，
> 请在每台电脑的「设置 → 安全 → 固定密码」中修改。

## 主要特点

**界面**

- 全部窗口用 GPUI（Zed 编辑器的 Rust 界面框架）重写，支持浅色、深色和自定义背景图片。
- 设备列表支持拖动排序、收藏和备注名；可以直接粘贴对方发来的 ID 和密码进行连接。

**画面与性能**

- 默认 60 帧、100% 比特率，自动调整码率，开启硬件编解码；支持 H.265、H.264、AV1、VP9 和 VP8。
- 改进了画面采集节奏，减少重复帧和丢帧，修复 Linux 只有 20～30 帧的问题。
- 被控电脑没有硬件编码时（如虚拟机），画面剧烈变化时帧率会下降，可在远控窗口的「显示」菜单改用 VP9。

**无人值守**

- 安装时授权一次，之后重启、锁屏、登录界面和 UAC 画面都能远程控制。
- 开机自启并隐藏在托盘；后台服务意外退出后自动恢复。

**连接与文件**

- 连接诊断显示直连或中继、延迟、帧率和码率，可导出脱敏报告；也能测试服务器是否连通。
- 可在远控窗口里直接传文件，不用再次输入密码；可通过远控连接打开对方电脑的 RDP。
- 隐私屏支持 Windows 和 GNOME Wayland，默认关闭。

**更新**

- 从自己的站点获取更新，校验 Ed25519 签名和 SHA-256，经同意后自动安装并重新打开。

## 与 RustDesk 的区别

- 删除了 macOS、iOS、Android、Web 版本，以及 Flutter 和 Sciter 界面。
- 关闭远程打印、摄像头、远程终端、TCP 隧道（对方本机的 RDP 除外）、聊天和语音通话、屏蔽本地输入。
  官方客户端尝试使用这些功能时会被拒绝。
- 关闭账号登录、地址簿、设备组和官方更新。
- 服务名仍为 `RustDesk`，同一台电脑不要同时运行另一套 RustDesk。

## 构建

- Windows：在仓库根目录运行 `.\build-personal-lite.ps1` 生成安装包，加 `-Portable` 同时生成单文件版。
- Linux：运行 `wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh`。

产物在 `build/personal/`。环境准备和实现细节见 [docs/personal-build.md](docs/personal-build.md)，
更新发布流程见 [docs/personal-updates.md](docs/personal-updates.md)。

## 目录

- `src/gui/`：GPUI 界面
- `src/personal/`：个人版默认配置、连通性测试和签名更新
- `src/server/`：被控端的画面、声音、剪贴板和输入
- `src/platform/`：Windows 和 Linux 平台代码，包括安装与后台服务
- `libs/`：屏幕采集、输入、打包等子库，其中 `libs/hbb_common` 为子模块

## 许可证

与 RustDesk 相同，采用 [AGPL-3.0](LICENCE)。界面使用的 GPUI 与 GPUI Kit 为 Apache-2.0 许可。
