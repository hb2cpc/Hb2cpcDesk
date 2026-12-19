# Hb2cpcDesk 构建与运行说明

本文记录 Hb2cpcDesk（`personal-lite` 构建）的现状：怎么构建、运行时做了什么、内置了哪些
默认值、关闭了哪些功能，以及尚未解决的限制。项目简介和与 RustDesk 的区别见
[README](../README.md)，服务器域名与更新发布见 [personal-updates.md](personal-updates.md)。

- 只构建 Windows x64 和 Linux x64，都使用 `personal-lite` 特性和 GPUI 界面（`src/gui/`）。
- `personal` 特性提供个人版配置（`src/personal.rs`），`personal-lite` 在其上加入 GPUI 主窗口、
  无人值守服务、开机自启、PE 被控窗口、签名更新等。原版（不带这两个特性）的代码分支仍保留，
  但不再构建和测试。
- 个人版独立版本号在 `res/personal/version.txt`，RustDesk 协议版本保持 1.5.0。

## Windows 构建

### 环境

`build/personal-tools/` 存放本机安装的工具，不纳入 Git，也不需要复制到被控电脑：

| 目录 / 文件 | 用途 |
| --- | --- |
| `llvm/` | LLVM 15.0.6，供 bindgen 使用（`LIBCLANG_PATH`） |
| `vcpkg/` | 固定提交的 vcpkg，依赖装在 `installed/x64-windows-static` |
| `python/` | 装有 Brotli 的 Python 虚拟环境，用于打包和校验 |
| `usbmmidd_v2.zip` | 虚拟显示器驱动，构建时自动下载并打进 EXE |
| `ubuntu-login.xml` | Ubuntu 主机的登录凭据（用法见 AGENTS.md，清理时保留） |

Rust、Git、CMake 和 Visual Studio 2022 C++ 生成工具沿用本机安装。`personal-env.ps1` 设置
`PATH`、`LIBCLANG_PATH`、`VCPKG_ROOT` 等环境变量。Cargo 依赖使用用户目录下的标准缓存，
避免 Windows 路径超长。

在另一台电脑准备环境时，安装 Rust（MSVC）、Visual Studio C++ 桌面开发组件、CMake、LLVM
和 vcpkg，再安装 `vcpkg.json` 中的依赖：

```powershell
& "$env:VCPKG_ROOT/vcpkg.exe" install --triplet x64-windows-static --x-install-root "$env:VCPKG_ROOT/installed"
```

项目内的 vcpkg overlay 端口在 `res/vcpkg/`（aom、ffmpeg、libvpx、libyuv、opus、mfx-dispatch）。
注意：工具链（MSVC、CMake 等）更新后，`vcpkg install` 会判定全部依赖需要重建（包括 FFmpeg，
耗时数小时），改动端口前先用 `--dry-run` 确认影响范围。

### 构建步骤

在仓库根目录运行 `.\build-personal-lite.ps1`，或双击 `build-personal.cmd`。脚本依次：

1. 下载缺少的 `usbmmidd_v2.zip`（默认经 `http://127.0.0.1:7897` 代理，`-Proxy ''` 直连）；
2. 以 `release-lite` 配置（`opt-level = "z"`、LTO）编译 `rustdesk.exe`，特性为
   `personal-lite,hwcodec`，并编译 `dylib_virtual_display.dll`；
3. 把主程序（改名为 `Hb2cpcDesk.exe`）、虚拟显示器 DLL、驱动和 `LICENCE` 放进暂存目录，用
   `libs/portable/generate.py` 以 brotli（quality 11，16 MiB 窗口）压缩成 `data.bin`；
4. 以 `personal-setup` 特性编译启动器 `rustdesk-portable-packer`，把 `data.bin` 嵌入其中，得到安装包；
   加 `-Portable` 时再以 `personal-lite` 特性编译一次，同时得到单文件版；
5. 用 `check-personal-package.py` 逐个解压核对内嵌文件与暂存目录一致；
6. 校验通过后放进 `build/personal/`，删除以前构建的安装包、单文件版和时间戳暂存目录。构建失败时保留上一版。

| 产物 | 命令 |
| --- | --- |
| `Hb2cpcDesk-win-x64-<版本>-setup.exe` 安装包 | `.\build-personal-lite.ps1` |
| `Hb2cpcDesk-win-x64-<版本>-portable.exe` 单文件版 | `.\build-personal-lite.ps1 -Portable`（连同安装包） |
| `Hb2cpcDesk-linux-x64-<版本>.deb` | `build-personal-linux.sh`，见下文 |

版本取自 `res/personal/version.txt`。`-StageOnly` 只生成暂存目录里的包，不替换正式产物，常规交付不使用。

在 PowerShell 5.1 里调用脚本时不要加 `2>&1` 或 `*>` 重定向：cargo 写到 stderr 的警告会被
转成错误记录，触发脚本的 `$ErrorActionPreference = 'Stop'`。需要保存日志时用
`powershell -File build-personal-lite.ps1 > build.log 2>&1` 这种进程级重定向。

### 测试

```powershell
. .\personal-env.ps1
cargo test --locked --features personal-lite,hwcodec --lib personal::
```

共 17 项，覆盖个人版默认配置、预设密码、只放行本机 RDP、背景图处理、签名更新校验和服务器连通性测试。界面、跨电脑连接、UAC 和虚拟显示器
需要在实际电脑上检查。

## Linux 构建

在 WSL Ubuntu 22.04 中运行：

```powershell
wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh
```

- 工具链沿用 WSL 中 `~/rustdesk-cross-work` 的 Rust、vcpkg（含 FFmpeg）和 meson；GPUI 的
  Linux 依赖需要 Rust 1.95 以上，脚本固定使用 stable。
- Windows 检出是 CRLF，脚本先克隆一份 LF 的 HEAD，再拷入未提交和未跟踪的文件，经 git 转成 LF
  后编译，不改动 Windows 源码。编译输出放在项目盘临时目录，结束后清理源码副本和打包暂存。
- 特性为 `personal-lite,hwcodec,unix-file-copy-paste,drm,drm-wake`。打包沿用
  `build.py --package <目录> --drm`，包名 `rustdesk-unattended-wayland`，会替换同名包或官方
  `rustdesk` 包；随后把桌面项名称改为 Hb2cpcDesk、换成个人版图标，以 root 属主重新打包。
- 版本号带 `+hb2cpc.<时间>` 后缀，重复安装时 apt 按升级处理。
- 产物为 `build/personal/Hb2cpcDesk-linux-x64-<版本>.deb`，新包校验通过后才替换上一版。
- 安装：`sudo apt install ./Hb2cpcDesk-linux-x64-<版本>.deb`，已有的 ID、服务器设置和密码保留；安装后
  由 systemd 的 `rustdesk.service` 开机启动。

常规交付只构建 Windows 安装包，Linux deb 仅在需要时构建。

## 运行（Windows）

### 安装包

安装包把程序装到 `C:\Program Files\Hb2cpcDesk`，位置固定。它把内嵌文件解包到临时目录，
以 `--setup` 打开安装窗口（`src/gui/installer.rs`，用 GPUI 绘制，跟随深浅色），结束后删除临时目录。
点「安装」后弹一次 UAC，提权的部分在 `src/platform/windows/personal_install.rs`：

- 先复制到 `Hb2cpcDesk.new`，再停止服务和正在运行的程序，整个文件夹改名替换；替换失败时恢复旧版。
- 在公共桌面和开始菜单创建「Hb2cpcDesk」快捷方式，并登记到系统的「已安装的应用」。
- 安装并启动后台服务，首次打开时不再弹 UAC。已有服务改为指向安装目录。已正式安装另一套 RustDesk 时
  不处理服务。
- 删除单文件版解包的 `%LOCALAPPDATA%\Hb2cpcDesk`。已安装的程序直接运行，不再解包。

在「已安装的应用」里卸载会打开同样风格的窗口（`--setup-uninstall`，先把自己复制到临时目录），移除服务、
开机自启项、快捷方式、虚拟显示器驱动和程序文件，保留 ID、密码和设置（`%APPDATA%\RustDesk`）。临时副本
在下次重启时删除。

电脑上已安装时，双击单文件 EXE 会转为打开已安装的程序，因为后台服务只接受同一路径的界面。要试用新构建，
请运行新的安装包。单文件 EXE 仍用于免安装运行和 Windows PE。

### 单文件与解包

启动器把内嵌文件解包到
`%LOCALAPPDATA%\Hb2cpcDesk\`，按 MD5 跳过未变化的文件，再启动其中的 `Hb2cpcDesk.exe`。
配置沿用 RustDesk 的用户配置位置，不保存在 EXE 旁边。

若旧版本仍在运行，解包目录中的程序被占用，手动打开新 EXE 会继续启动旧版本；手动替换前先从托盘退出。
程序内更新会用 `--after-update` 启动新 EXE：它最多等待 30 秒，旧程序退出后才解包。

### 无人值守服务

- 新电脑第一次正常打开时（不含 `--autostart`），若没有本程序的服务、也没有正式安装的另一套
  RustDesk，在主窗口和内置服务端启动前弹出一次 UAC。同意后安装 SYSTEM 服务：
  `sc create RustDesk binPath= "<解包目录>\Hb2cpcDesk.exe --service" start= auto`，显示名
  「Remote Control Service」，设置 `SoftwareSASGeneration=1`，把当前用户的 ID、密钥和密码复制到
  服务的配置目录后启动服务。拒绝则本次以普通权限运行，下次打开再询问。
  实现见 `src/platform/windows.rs` 的 `maybe_auto_enable_unattended`。
- 服务运行后，重启、锁屏、登录界面和 UAC 画面都能被远程控制。界面只连接服务的 SYSTEM
  `--server`，不再自己启动服务端（IPC 要求两端是同一个 EXE 路径）。
- 安装时用 `sc sdset` 给交互用户（IU）加了「启动」权限：再次打开程序时界面直接启动服务，不弹
  UAC；普通用户不能停止、修改或删除服务。服务无法启动时（例如旧版本装的服务缺少该权限）会再
  弹一次 UAC，原地修复。
- 服务每次启动时用 `sc failure` 登记恢复动作：意外退出后 5 秒由 Windows 重新启动，一小时内第三次起
  间隔 30 秒。`--server` 退出则由服务立即拉起。Linux 由 systemd 的 `Restart=always` 负责。
- 崩溃原因追加到日志目录的 `panic.log`（服务端在
  `C:\Windows\ServiceProfiles\LocalService\AppData\Roaming\RustDesk\log`，界面在
  `%APPDATA%\RustDesk\log`），超过 1 MB 时重新开始。
- 托盘「退出」通过 IPC 请服务自己执行 `sc config start= demand` 和 `sc stop`，退出后没有进程在
  运行，开机也不会启动；服务保持注册，下次打开程序时恢复为自动启动。
- 「设置 → 卸载服务」（目前隐藏，见 `src/gui/settings.rs` 的 `SHOW_UNINSTALL_SERVICE`）删除开机自启项并请服务删除自身，失败时弹 UAC 执行 `sc stop` / `sc delete`，
  然后退出程序。也可在管理员命令行执行 `sc stop RustDesk` 与 `sc delete RustDesk`。
- 机器上已正式安装另一套 RustDesk（有官方安装程序写的卸载项）时不安装服务，避免冲突。
- 关闭原版的 `pre-elevate-service`：没有服务时以普通权限运行，需要操作管理员窗口时由被控端
  「提升权限」或控制端请求提权，经一次 UAC 后由原版的高权限辅助进程处理。

### 开机自启、单实例与托盘

- 开机自启默认开启（设置里可关闭）。每次正常启动把启动器当前路径写入
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `hb2cpc-remote-control`（参数
  `--autostart`）；移动 EXE 后手动运行一次即可更新路径。启动器通过环境变量
  `RUSTDESK_PERSONAL_LAUNCHER` 传入自身路径。
- `--autostart` 启动时主窗口隐藏在托盘，只尝试启动服务，从不弹 UAC。
- 单实例：命名互斥量 `Local\hb2cpc-remote-control-main`，已有主程序时只把它的窗口调到前台。
  `--no-server` 和 PE 模式不受影响。
- 关闭主窗口时隐藏到托盘；托盘图标未就绪时最小化到任务栏。

### 从旧版本升级

内部标识保持不变，旧版的配置、服务和自启项直接沿用：服务名 `RustDesk`、自启项
`hb2cpc-remote-control`、单实例互斥量 `Local\hb2cpc-remote-control-main`。

旧版解包在 `%LOCALAPPDATA%\rustdesk-personal-lite`。从那里升级且已启用无人值守时，从托盘退出
旧实例后手动打开新版，同意提权后程序会把服务登记的路径改为新目录并重启服务；登录自启会等到
手动完成这次升级。程序内更新沿用同一解包目录，服务登记的路径不变，无需再次提权。

### Windows PE

在 Windows PE x64 中自动显示原生被控窗口（窗口类 `Hb2cpcDeskPersonalPE`，见 `src/pe_host.rs`），
显示设备 ID、密码、连接状态和退出按钮，按系统 DPI 缩放。使用 GDI 截屏和软件编解码。普通
Windows 上可传入 `--pe` 预览。PE 映像需包含实际网卡的驱动并完成网络初始化；PE 重启后需重新
运行程序，配置能否保留取决于用户配置目录是否落盘。PE 窗口没有更新入口。

## 运行（Linux）

- 后台服务由 deb 的 systemd 服务负责；开机自启开关、首次运行安装服务、单实例和 PE 窗口只在
  Windows 上提供。
- 被控端的连接小窗在 Wayland 会话里优先通过 XWayland 显示，因为 GNOME 会忽略 Wayland 窗口
  请求的位置；没有可用的 X 服务器时仍用 Wayland。
- 主题跟随系统时读取 GNOME 的 `color-scheme`（`prefer-dark`）或 `gtk-theme` 名称中的 dark。
- 隐私屏（默认关闭，在被控端设置里允许）只支持 GNOME Wayland：把显示器的 gamma 表清零使其变黑，
  画面采集不受影响。由 `systemd-run --user` 启动的守护进程持有，断开连接或服务退出时自动恢复。
  不屏蔽本地键盘和鼠标。
- RDP：控制端优先用 Remmina 打开，其次是 FreeRDP（`xfreerdp3` / `xfreerdp`）；Remmina 不接收
  保存的 RDP 密码，会自己询问。

## 内置默认值

个人版首次运行无需填写服务器。用户已保存的设置优先于下列默认值。

| 项目 | 默认值 |
| --- | --- |
| ID 服务器 | `hb2cpc.top` |
| 中继服务器 | `hb2cpc.top` |
| API 服务器 | 空 |
| Key | `j6pIp9xgt0alg3lb05zGFeKEUb94GJL5jKursIi5oGs=` |

- **密码**：内置一个所有电脑共用的预设固定密码，以 hbb_common 的预设密码机制保存（程序里只有
  加盐哈希）。本机设置过固定密码的以本机为准。知道 ID 的人都能连接，需要更高安全性时在
  「设置 → 安全」中修改。
- **接受方式**：密码或点击（`approve-mode = both`），同时允许一次性密码和固定密码；一次性密码
  6 位、不限纯数字。对方输入正确密码则直接连上，否则被控端弹窗选择允许或拒绝。
- **默认开启**：键盘鼠标、剪贴板、文件传输、音频、远程重启、远程修改配置、局域网发现、IP 直连
  （端口 21118）、传入会话时保持屏幕常亮、硬件编解码、自适应码率、UDP 打洞、不安全 TLS 回退。
- **默认关闭**：空闲自动断开、仅主窗口打开时接受连接、会话结束锁屏、会话录制、远程去除壁纸、
  WebSocket。
- **画面**：新设备默认「适应窗口」，自定义画质（100% 比特率、60 fps）；已保存的设备保留原有设置。
- **固定的设置**：语言为简体中文；服务保持运行（不能停止）；访问方式固定为自定义权限；关闭账号、
  地址簿、设备组、官方更新检查和自动更新。

## 功能范围

被控端拒绝以下功能，界面入口已隐藏，官方客户端尝试发起时返回错误：远程打印、摄像头、远程
终端、TCP 隧道、屏蔽本地输入；聊天消息被忽略，语音通话请求被拒绝。

TCP 隧道只放行一种目标：被控端自己的 RDP 端口。Windows 读取注册表
`RDP-Tcp\PortNumber`（默认 3389）；Linux 为 GNOME 远程桌面的 3389（远程登录）和 3390（远程登录
占用 3389 时的桌面共享），在 RDP 设置里把端口改成 3390 即连接当前桌面。

保留：远程桌面、键盘鼠标、剪贴板（含文件复制粘贴）、文件传输（被控端以服务运行时可在远控窗口
内直接传文件）、声音、多显示器、虚拟显示器、远程重启、局域网发现、提权、会话录制、连接诊断。

## 体积

- 当前单文件 EXE 约 11.93MB（2026-12-17），其中主程序未压缩约 38.6MB。
- 最大的组成部分是 libaom（AV1，未压缩约 8–9MB）、FFmpeg 硬件编解码（约 3.8MB）和 GPUI。
- 已做：`release-lite` 编译配置；根 crate 与 GPUI 共用 `image 0.25`，只开 ico/jpeg/png/webp；
  brotli 窗口提高到 16 MiB。
- 不要更换打包压缩格式或使用加壳工具：曾试过 xz（带 x86 过滤器），可小约 0.9MB，但火绒立即把
  新 EXE 判为「Backdoor/Agent.oi」并隔离（xz 是杀毒软件能解开检查的标准格式）。
- 未做：libaom 改为仅实时编码、关闭高位深可再省约 1MB，但需要重建 vcpkg 依赖（见上文）。
  再往下只能去掉功能：去掉 AV1 估计可省 2–3MB，去掉硬件编解码约 1.2MB。

## 已知限制

- 使用单文件 EXE 时，服务运行的 EXE 在用户可写的 `%LOCALAPPDATA%\Hb2cpcDesk` 下（IPC 要求界面和服务同一路径），
  同一用户下的其他程序理论上可替换它来获得 SYSTEM 权限。用安装包安装的没有这个问题。
- 所有分发出去的电脑共用预设固定密码，公开分发前应逐台修改。
- 不自动卸载已有的 RustDesk 或停止其系统服务；同一台电脑不要同时运行两套。
- 只支持 x64；Windows 7 兼容性未验证。

## 历史

主要变更按时间排列，细节见 Git 提交记录。

- 2026-10-01：基于 RustDesk 1.5.0 的 Flutter 便携版个人构建（已废弃）。
- 2026-12-01 至 12-07：改用 Sciter 界面的 `personal-lite` 单文件版；无人值守服务、开机自启、
  单实例、PE 被控窗口；改名 Hb2cpcDesk；修正 Linux DRM / Wayland 采集节奏，Linux 探测
  `hevc_vaapi`。
- 2026-12-10 至 12-14：Linux deb；服务器改为 `hb2cpc.top`；恢复 AV1；签名自更新；只放行本机
  RDP；连接诊断；会话内传文件；主界面和设置重做。
- 2026-12-14 至 12-15：删除 Flutter、macOS、iOS、Android、Web 代码和上游的 CI、打包脚本、
  多语言文档，只保留 Windows x64 和 Linux x64。
- 2026-12-16：所有窗口改用 GPUI，删除 Sciter 界面、`sciter.dll` 和 `libsciter-gtk.so`。
- 2026-12-17：删除 GPUI 迁移后已无调用方的代码和过时文件；`image` 去重、brotli 窗口加大，
  EXE 由 12.38MB 降到 11.93MB。
