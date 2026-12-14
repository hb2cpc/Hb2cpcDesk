# 个人便携版（Windows x64）

这是源码内置的 `personal` 构建配置，不需要官方签名的 `custom.txt`。
不传 `--personal` 的原版构建保留原有实现。

## 当前轻量版

双击根目录的 \`build-personal.cmd\` 构建，分发文件是
\`build/personal/Hb2cpcDesk.exe\`。编译使用 Rust、Visual Studio C++、
LLVM、vcpkg 和装有 Brotli 的 Python。构建时验证 Sciter DLL 的固定 SHA-256，
打包并校验内嵌文件后替换旧 EXE。下方 Flutter 的详细记录对应旧构建脚本
\`build-personal.ps1\`。

- 普通 Windows x64 使用内嵌的 Sciter 界面，可主动连接也可被控。主界面的设备区
  提供「最近会话」和「收藏」，通过设备菜单管理收藏。「设置」从主界面右上角打开。
- 设置按常规、安全、网络、画面与性能、音频、录屏和关于分组。默认编解码提供自动、
  VP8、VP9、AV1、H.264 和 H.265，新设备使用该默认值，已保存的设备可在远控窗口单独调整。
  Windows 提供 DirectX 截屏和远控窗口的 Direct2D 硬件渲染开关。
- 设置可分别开启传入和传出会话自动录制。传出录制还需被控端允许，Windows 后台服务录制
  使用单独的保存目录。新配置的两个自动录制开关和允许控制端录制开关均默认关闭。
- 远控窗口的「操作 → 连接诊断」显示直连或中继、已知的选择原因、传输协议和会话质量。
  面板和连接失败对话框可导出 TXT 报告，报告仅包含诊断字段。丢包率缺少统一统计时标为不可用。
- Windows PE x64 自动显示原生被控窗口，提供设备 ID、密码、连接状态和退出。
  使用 GDI 截屏和软件编解码。在普通 Windows 上也可以传入 \`--pe\` 测试被控界面。
  PE 映像需具备用于实际网卡的驱动并完成网络初始化。PE 重启后需重新运行程序，
  配置能否保留取决于 PE 的用户配置目录是否落盘。

### 2026-12-01 界面与体积优化

- 乱码：内嵌的 `index.html` 没有声明字符集，Sciter 按系统 GBK 解码界面脚本里的中文。
  已在 `src/ui/index.html` 加入 UTF-8 声明；走翻译接口的文字原本就正常。
- 主界面重做为「允许控制本机」「远程控制其他电脑」两张卡片加最近会话列表，ID 和一次性
  密码大字号显示，可一键复制；设置页改为分组列表（常规／其他／关于），支持浅色／深色。
- PE 原生窗口按系统 DPI 缩放、使用雅黑字体和白色背景，状态带颜色；无任务栏时关闭按钮
  会先确认再退出。
- 当时的体积优化：`rustdesk.exe` 使用新增的 `release-lite` 配置（`opt-level = "z"`，原版 `release`
  不变）；`personal-lite` 启用 `scrap/no-av1`，不链接 libaom，协商时声明不支持 AV1，
  对方自动使用 VP9／VP8／H.264／H.265。单文件 EXE 由 14.0MB 降到约 9.9MB
  （10,360,832 字节）。当前轻量版已恢复 libaom 和 AV1 支持。
- 已在本机截图检查主界面、设置三页、深色主题和 PE 窗口；跨电脑连接、UAC 和虚拟显示器
  仍需在目标电脑实测。若旧版本仍在托盘运行，解包目录中的 `rustdesk.exe` 被占用，
  新 EXE 会继续启动旧版本，更新前需先从托盘退出。

### 2026-12-02 深色主题与品牌

- 修复从设置页返回后左下角出现的 `null`；深色主题下补齐下拉框、弹出列表、右键菜单、
  对话框和滚动条配色；复选框改为自绘开关；会话卡片改为中性头像样式，隐藏已禁用的
  TCP 隧道和 RDP 菜单项。
- 新图标位于 `res/personal/`（`icon.ico` 用于 EXE、打包器和托盘，`icon.png` 用于
  Sciter 窗口），仅 `personal-lite` 使用，原版图标不变。窗口标题和托盘提示为“远程桌面”。
  「设置 → 关于」保留“基于 RustDesk 开源项目”和许可证说明。
- 所有 Sciter 窗口加载时由 `personal::decorate_html` 加上个人版样式类和已保存的主题，
  共用配色、菜单、下拉框和对话框样式放在 `common.css`。被控端连接管理窗口、远程控制
  工具栏和文件传输页已按同一风格重做并支持深色；隐藏了已禁用的聊天、录屏、屏蔽输入、
  隐私模式和 TCP 隧道入口。主题在窗口打开时读取，已打开的窗口需重开后生效。
- 远程控制工具栏用模拟数据截图检查过，连接管理窗口只核对了深色状态。

### 2026-12-02 远程控制窗口

- 新增「适应窗口」显示方式（`view_style = adaptive`）：远程画面按窗口大小等比放大或缩小。
  个人版新连接默认使用它；已经连过的设备保留原来保存的方式，在工具栏「显示」菜单里
  切换，选择按设备保存。
- 工具栏改为靠左排列：设备 ID 胶囊、屏幕切换、显示、传文件、操作、键盘、全屏。
  「显示」菜单只保留显示方式、画质（清晰优先／均衡／流畅优先／自定义）和常用开关，
  不再列出编码器；「操作」菜单为发送 Ctrl+Alt+Del、锁定、重启、远程系统密码、截图、刷新。
- 工具栏和菜单用模拟的对方信息截图检查过；真实连接下的显示效果需在两台电脑上确认。

### 2026-12-02 名称与主页精简

- 程序显示名称改为「hb2cpc-远程控制」（窗口标题、托盘提示、PE 窗口、关于页），
  定义在 `src/personal.rs` 的 `APP_TITLE` 和 `index.tis` 的 `personal_app_name`。
- 主页左上角改用应用图标本身（方形），两张卡片标题简化为「本机ID」「远程ID或IP」。
- 去掉收藏标签和右键菜单中的收藏项；会话列表固定为列表视图，不再显示视图切换按钮。
  之前停在收藏页的配置会自动回到最近访问。

### 2026-12-02 控制窗口乱码与主界面排版

- 控制窗口和连接管理窗口的中文乱码：内嵌页面未声明字符集。`personal::decorate_html`
  现在为所有窗口页面插入 UTF-8 声明。此前用“从磁盘加载界面”的调试版验证，掩盖了问题；
  之后的界面检查改用与发布版相同的内嵌方式，配合模拟数据截图。
- 主界面：两张卡片固定等高，标题行、主数值、操作行逐行对齐；会话改为整行列表，
  单击填入远程ID，双击直接连接；最近访问／已发现改为胶囊标签，搜索框靠右。

### 2026-12-02 开机自启与体积

- 开机自启默认开启（`personal-autostart`，设置 → 常规 → 启动可关闭）。每次正常启动时，
  主程序把单文件 EXE 的当前路径写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
  的 `hb2cpc-remote-control`（参数 `--autostart`），关闭开关即删除该项；移动 EXE 后手动
  运行一次即可更新路径。启动器通过环境变量 `RUSTDESK_PERSONAL_LAUNCHER` 传入自身路径。
- `--autostart` 启动时主窗口隐藏在托盘，不发起提权（UAC）请求，避免无人值守的电脑在登录后
  被 UAC 窗口卡住、无法接受连接；需要时在会话中提权。
- EXE 文件属性（文件说明、产品名称，任务管理器中可见）改为「hb2cpc-远程控制」，
  版权声明保留。
- 体积：试过用 xz（带 x86 过滤器）代替 brotli 打包，单文件可小约 0.9MB，但火绒立即把新 EXE
  判为「Backdoor/Agent.oi」并隔离（xz 是杀毒软件能解开检查的标准格式）。已恢复 brotli，
  当前版本未被报毒。不建议再更换为常见压缩格式或使用加壳工具。进一步缩小只能去掉功能：
  硬件编解码约 1.2MB，虚拟显示器约 0.3MB。

### 2026-12-02 单实例与被控窗口

- 单实例：正常启动时用命名互斥量 `Local\hb2cpc-remote-control-main` 判断，已有主程序（包括
  开机自启后隐藏在托盘的那个）时只把已有主窗口调到前台并退出，不再出现两个关不掉的窗口。
  `--no-server` 和 PE 模式不受影响。
- 被控时的连接窗口改为 320×190 的紧凑卡片：头像、名称、ID、状态与计时，只保留接受／拒绝、
  断开连接（可提权时另有「提升权限」）。权限图标按钮全部去掉，权限按默认全部开启。
  窗口默认出现在桌面工作区右下角，连接被接受 3 秒后自动最小化。

### 2026-12-02 默认固定密码

- 内置默认固定密码 `@Public123`：以 hbb_common 的预设密码机制写入 `HARD_SETTINGS`
  （`password` 为 `"00" + base64(sha256(密码 + salt))`，程序里只有哈希和 salt）。
  本机已设置过固定密码的，以本机设置为准；在设置里改密码会覆盖默认值。
  所有分发出去的电脑共用这个密码，知道 ID 的人都能连接，需要更高安全性时应在各电脑上改掉。
- 主界面一次性密码旁的编辑下拉菜单（访问方式、密码类型、清除密码、双重认证等）已隐藏；
  修改固定密码在「设置 → 常规」。
- 新增回归测试 `personal_profile_presets_the_default_permanent_password`。

### 2026-12-02 被控端同时显示允许和拒绝

- 默认接受方式由「仅密码」改为「密码或点击」（`approve-mode = both`）。对方发起控制时，
  被控端弹窗同时有「允许」和「拒绝」；对方输入正确密码则直接连上，不需要点击。

### 2026-12-03 无人值守控制（首次启动自动安装系统服务）

- 问题：便携版以普通用户身份运行，主控端无法点击被控端的 UAC 提示或登录界面——Windows
  只允许 **SYSTEM** 进程操作安全桌面；电脑重启后也没人在场再点一次 UAC。
- 方案：不再提供开关，默认开启。在新电脑上第一次正常打开程序时（不含 `--autostart`
  自启），若没有本程序的服务、也没有另装的 RustDesk，就在界面和内置服务端启动**之前**弹出
  一次 UAC。用户点「是」后安装 SYSTEM 服务：`sc create {app} binPath= "<便携解压出的
  rustdesk.exe> --service" start= auto`、置 `SoftwareSASGeneration=1`，并把当前用户的配置
  （ID、密钥、固定密码）复制到服务的配置目录，然后启动服务。服务开机自启，重启、锁屏、登录
  界面、UAC 都能被主控控制，以后打开程序不再弹 UAC。点「否」则这次照常以普通权限运行，
  下次打开会再问。实现是 `src/platform/windows.rs` 的 `maybe_auto_enable_unattended`，
  `src/core_main.rs` 里一行钩子调用，走加固的 `installer_handoff::run_cmds` 提权执行。
- 托盘「退出」会停止服务：界面通过 IPC 请服务自己的 SYSTEM `--server` 执行
  `sc config start= demand` 再 `sc stop`（它本来就有 SYSTEM 权限，不用弹 UAC）。退出后没有任何
  进程在运行，开机也不会启动；服务只是保持注册。只关窗口（隐藏到托盘）不影响服务。
- 再次打开程序时不弹 UAC：安装时用 `sc sdset` 在 Windows 默认服务权限上给交互用户（IU）加了
  「启动」权限（RP），界面直接 `sc start` 拉起服务；服务启动时（`--service`）自己把启动类型改回
  `auto`，所以控制期间意外重启也能恢复。普通用户只能启动这个服务，不能停止、修改或删除它
  （已用 Basic User 身份实测：start 成功、stop 拒绝访问）。若服务无法启动（例如旧版本装的服务
  没有这项权限），会再弹一次 UAC，原地修复（`sc config` + `sdset`）而不是重建。登录自启
  （`--autostart`）只尝试启动服务，从不弹 UAC。
- 为什么放在服务端启动之前：服务一启动就会关闭占用主 IPC 管道的进程。若界面已经自带服务端，
  安装时界面会被关掉；提前安装则管道空闲，服务的 SYSTEM `--server` 直接接管，界面只做连接。
- 服务直接运行便携解压出的那个 exe：IPC 会校验对端 exe 路径必须一致，界面和服务端用同一路径
  才能连上。服务存在时（`personal_service_installed()`，看
  `HKLM\SYSTEM\CurrentControlSet\Services\{app}`）界面不再自启服务端，只连接服务。
- 安全护栏：机器上已正式安装另一套 RustDesk（有官方安装程序写的 Uninstall 注册表项）时不安装，
  避免冲突；只是默认目录里残留一个 rustdesk.exe（`is_installed()` 会误判）不算，否则会挡住服务、
  主控端点不了 UAC；服务名
  沿用 "RustDesk"，DisplayName 为「Remote Control Service」。彻底卸载：
  管理员命令行 `sc stop RustDesk` 后 `sc delete RustDesk`。
- 已知限制：服务运行的 exe 在用户可写的 `%LOCALAPPDATA%\rustdesk-personal-lite` 下（IPC 要求
  界面和服务端同一路径），同一用户下的其他程序理论上可替换它来获得 SYSTEM 权限。

### 2026-12-07 改名 Hb2cpcDesk

- 显示名称（窗口标题、托盘提示、PE 窗口、关于页、EXE 文件说明和产品名称）改为
  「Hb2cpcDesk」，分发文件改为 `build/personal/Hb2cpcDesk.exe`。
- 内部标识不变，旧版的配置、服务和开机自启可直接沿用：解包目录
  `rustdesk-personal-lite`、服务名 "RustDesk"、自启注册表项 `hb2cpc-remote-control`、
  单实例互斥量 `Local\hb2cpc-remote-control-main`、PE 窗口类名 `RustDeskPersonalPE`。
- 用新 EXE 替换旧的 `RustDeskPersonal.exe` 后启动一次，开机自启项会自动指向新文件。

### Windows 个人版解包路径

- 单文件启动器将程序解包到 `%LOCALAPPDATA%\Hb2cpcDesk\Hb2cpcDesk.exe`。
- 从 `rustdesk-personal-lite` 路径升级且已启用无人值守时，从托盘退出旧实例，再手动打开新版。确认更新后台服务并同意 Windows 提权后，程序会更新服务登记路径并重启服务。设备配置沿用原位置。登录自启会等到手动完成此次升级。

### 2026-12-10 Linux x64 deb

- 构建：在 WSL Ubuntu 22.04 中运行
  `wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh`，
  产物为 `build/personal/Hb2cpcDesk-linux-x64.deb`。工具链沿用 WSL 中
  `~/rustdesk-cross-work` 已有的 Rust、vcpkg（含 FFmpeg）和 meson。Windows 检出是 CRLF，
  脚本先克隆一份 LF 的 HEAD，再拷入未提交和未跟踪的文件并经 git 转为 LF 后编译，
  不改动 Windows 源码。Linux 编译输出写入项目盘的临时目录。构建结束时清理本次的源码副本、
  编译输出和打包暂存，新 DEB 校验通过后才替换上一版。
- 与 Windows 相同的 Sciter 界面（`personal-lite`），另加 `hwcodec`、`unix-file-copy-paste`、
  `drm`、`drm-wake`，与之前服务器上那个 Flutter 版 deb 的采集能力一致。Sciter 运行库
  `libsciter-gtk.so` 与 Windows 的 `sciter.dll` 取自同一 sciter-sdk 提交，构建时校验 SHA-256。
- 打包沿用 `build.py --package <目录> --drm`：包名 `rustdesk-unattended-wayland`，
  会替换此前装的同名包或官方 `rustdesk` 包，安装后由 systemd 的 `rustdesk.service`
  开机启动。之后把桌面项名称改为 Hb2cpcDesk、图标换成个人版图标，以 root 属主重新打包。
- 窗口标题和隐藏设置项的默认值（ABR、壁纸、WebSocket、UDP、TLS 回退）原先只在 Windows
  生效，现在 `personal-lite` 各平台都生效。
- 仍只在 Windows 上的：开机自启开关和首次运行安装服务（Linux 由 deb 的 systemd 服务负责）、
  PE 被控窗口、自绘标题栏、单实例、远程窗口内的「传文件」面板（Linux 上点传文件会打开
  独立的文件传输窗口）。
- 主题跟随系统时，Linux 读取 GNOME 的 `color-scheme`（`prefer-dark`）或 `gtk-theme` 名称中的 dark。
- Wayland 会话下 Sciter 无法移动、设定大小或拖动自己的窗口（被控连接小窗停在屏幕中间、
  高度不够、拖不动），因此有 `DISPLAY` 时设置 `GDK_BACKEND=x11`，界面经 XWayland 运行；
  已自行设置 `GDK_BACKEND` 时不覆盖。屏幕采集和输入不读取该变量，不受影响。
- deb 版本号带 `+hb2cpc.<时间>` 后缀，重复安装时 apt 按升级处理。
- 安装：`sudo apt install ./Hb2cpcDesk-linux-x64.deb`。已有的 ID、服务器设置和固定密码保留。

## 域名与更新

Windows 和 Linux x64 轻量版在「设置 → 关于」提供独立的检查更新和下载入口。
部署、签名与验证步骤见 [腾讯云域名与更新发布](personal-updates.md)。

## 功能范围

关闭账号登录、服务器地址簿和设备组；保留本地收藏、最近连接和设备备注。
关闭远程打印、摄像头、远程终端、TCP 隧道、聊天／语音通话、
隐私模式和屏蔽本地输入，隐藏对应桌面入口。关闭官方更新检查和自动更新。
被控端会拒绝禁用功能，控制端的额外连接类型也会返回错误。

保留远程桌面、鼠标键盘、剪贴板、文件传输、远程重启、加密、密码认证、提权、
日志与托盘。Windows 和 Linux 设备之间的右键菜单保留 RDP，被控端只允许转发到本机
RDP 端口，其他隧道目标仍被拒绝：Windows 读取注册表 `RDP-Tcp\PortNumber`（默认 3389）；
Linux 为 GNOME 远程桌面的 3389（远程登录）和 3390（远程登录占用 3389 时的桌面共享），
在 RDP 设置里把端口改成 3390 即连接当前桌面。Linux 控制端优先用 Remmina 打开 RDP，
其次是 FreeRDP（`xfreerdp3`／`xfreerdp`）；Remmina 不接收保存的 RDP 密码，会自己询问。
局域网发现、远程声音、多显示器、虚拟显示器继续保留。
当前版本仅供便携运行，关闭主程序安装、静默安装和 Windows 服务安装。
网络／服务器设置仍可编辑。个人版内置以下默认值，首次运行无需手动填写；
用户已保存的服务器配置优先于默认值。

服务在程序运行期间保持开启。主窗口关闭按钮将其隐藏到通知区域，点击托盘图标
可以恢复窗口，右击托盘图标并选择「退出」可结束程序。托盘图标未就绪时，关闭
按钮将窗口最小化到任务栏。语言固定为简体中文，硬件编解码默认开启，可在「画面与性能」关闭。

| 项目 | 默认值 |
| --- | --- |
| ID 服务器 | `hb2cpc.top` |
| 中继服务器 | `hb2cpc.top` |
| API 服务器 | 空 |
| Key | `63SgOQQn5ONgKICrCtA7XX8Q69yWm7M+QZYM6JQAsWE=` |

新配置默认使用密码接受连接，允许临时密码和永久密码，默认关闭会话结束自动锁屏。
永久密码由每台被控电脑首次运行时设置，控制端勾选记住密码后即可重复连接。
内置默认固定密码 `@Public123`（见下方 2026-12-02 记录），不会把一台电脑的 ID 和配置复制到其他电脑。
个人版设置只提供「常规」「其他」「关于」。密码和网络设置位于「常规」顶部，
可直接编辑。画质、显示比例、主题和音频输入随后排列。其他选项在「其他」页按用途分组。
新配置默认只允许密码访问，同时允许一次性密码和固定密码，
一次性密码为 6 位且不限纯数字。键盘鼠标、剪贴板、文件传输、音频、远程重启、远程修改配置、
局域网发现、IP 直连（21118）和传入会话保持屏幕常亮默认开启。空闲自动断开、仅主窗口打开时
接受连接和 PIN 解锁默认关闭。已有配置优先，已有密码、2FA 和白名单仍然有效。

本次精简以禁用功能和隐藏入口为主，没有大规模删除共享协议、编解码或依赖库。
个人打包脚本不携带远程打印驱动；其他共享库仍可能存在于二进制中。

## 构建准备

本机缺少的工具已安装到 `build/personal-tools/`：Flutter 3.24.5（Dart 3.5.4）、
LLVM 15.0.6、固定提交的 vcpkg、cargo-expand 1.0.95、
flutter_rust_bridge_codegen 1.80.1，以及用于打包的 Python 虚拟环境。
Rust、Git、CMake 和 Visual Studio 2022 C++ 编译组件沿用本机现有安装。
构建脚本自动加载这些工具；在资源管理器中双击根目录的 `build-personal.cmd` 即可构建。
工具目录是本地安装，不纳入 Git，也不需要复制到被控电脑。

项目内 Flutter 已应用官方 dropdown 补丁，并限制选择其支持的 Visual Studio 2019/2022，
避免误选本机的 Visual Studio 2026。项目内 vcpkg 优先使用其内置列表中的中科大 MSYS2
镜像，下载仍验证原始 SHA512。Cargo 依赖使用标准用户缓存，避免 Windows 路径超长。

如在另一台开发电脑重新准备环境，参考下面的版本和命令。

使用本仓库官方 Windows 构建的环境：Rust MSVC、Visual Studio C++ 桌面开发组件、
CMake、LLVM（设置 `LIBCLANG_PATH`）以及 vcpkg（设置 `VCPKG_ROOT`）。
Flutter x64 使用当前官方工作流的 3.24.5；打包脚本在编译前将官方 RustDesk 自定义
engine 的整套工具放入 SDK 缓存，使用匹配的 `gen_snapshot.exe` 生成界面快照。
打包前检查 `data/app.so` 的快照版本与引擎一致；不能只在编译后替换 DLL。另参照
`.github/workflows/flutter-build.yml` 的 Flutter dropdown patch 步骤。
安装 `vcpkg.json` 中的依赖，目标为 `x64-windows-static`。硬件编解码和显存渲染保留。

```powershell
& "$env:VCPKG_ROOT/vcpkg.exe" install --triplet x64-windows-static --x-install-root "$env:VCPKG_ROOT/installed"
```

首次 clone 不含生成的桥接文件，需要安装仓库官方工作流使用的工具：

```powershell
cargo install cargo-expand --version 1.0.95 --locked
cargo install flutter_rust_bridge_codegen --version 1.80.1 --features uuid --locked
```

在仓库目录执行：

```powershell
.\build-personal.ps1 -Check
.\build-personal.ps1
```

脚本默认通过 `http://127.0.0.1:7897` 下载构建依赖；可传 `-Proxy ''` 使用当前环境网络。
先检查依赖，随后初始化指定提交的子模块、获取 Flutter 依赖、生成缺失的桥接文件、
构建个人版，最后打包虚拟显示器资源和便携 EXE。唯一分发产物为
`build/personal/Hb2cpcDesk.exe`，不再生成 ZIP。新 EXE 的快照版本和全部
内嵌文件检查成功后替换当前 EXE，并删除 `build/personal/` 中的旧时间戳版本
目录和本次暂存目录。构建失败时保留此前可用的 EXE；编译工具目录不参与清理。

个人版使用 `build-personal.cmd`／`build-personal.ps1` 统一完成编译、校验和旧版本清理。

## 使用与验证

`Hb2cpcDesk.exe` 是唯一分发包，双击时解包到当前用户的本地应用数据目录。
打包沿用官方的静态运行库设置和自定义 engine；正式分发前应在干净的 Windows 电脑验证。
配置沿用原版的用户配置位置，不是把配置保存在 EXE 旁边的 U 盘模式。

Windows 便携启动固定关闭原版 `pre-elevate-service`（2026-12-02 起）：打开时不再
弹出 UAC。普通远程控制不受影响；对方要操作管理员窗口或 UAC 画面时，在被控端连接
窗口点「提升权限」，或在控制端「操作」菜单请求提权，确认一次 UAC 后使用原版的
高权限辅助进程处理屏幕和输入。辅助进程不注册为 Windows 系统服务，依随本程序运行；
主程序退出后沿用原版的 IPC 断开和看门狗机制结束。不是关闭 UAC 或绕过管理员密码，
拒绝授权时不能获得高权限。

首次提权提示必须由目标电脑本地用户授权；标准用户需提供管理员凭据。
便携提权用于管理员窗口和 UAC 画面，不代表开机前、注销后或所有安全桌面均可
无条件控制；本版没有开机常驻系统服务，也不自动修改系统的 Ctrl+Alt+Del 策略。
虚拟显示器仍是可选功能，使用它仍需要 Windows 允许安装相应驱动。

原版检测到已安装的 RustDesk 时可能使用既有后台服务，并跳过便携提权。
纯便携使用的目标电脑应避免同时运行另一套 RustDesk；本构建不自动卸载旧软件
或停止已有系统服务。显式 `--no-server` 启动不创建托盘或自动请求辅助进程提权。

在两台电脑上检查：桌面连接、文字和文件剪贴板、文件传输、声音、局域网发现、
多屏切换、虚拟显示器和 UAC 提权。重启后需重新启动并授权本程序。
检查设置页、设备卡片、连接菜单和远控工具栏没有被关闭功能的入口。
用原版客户端尝试向个人版发起摄像头、终端或隧道连接，应显示连接被拒绝。

Rust 回归检查：

```powershell
. .\personal-env.ps1
cargo test --locked --features personal --lib personal::tests
```

以下时间戳路径是历史构建记录，旧产物已由当前单文件构建流程清理。
本机于 2026-10-01 完成了 Windows x64 个人版编译及 EXE／ZIP 打包，
两项个人版回归测试通过；目录包执行 `rustdesk.exe --version` 成功返回 `1.5.0`。
已检查包内原生 DLL／EXE，没有额外 VC++ 运行库 DLL 依赖。
定制界面分析没有编译错误，原有的未使用导入和弃用 API 提示仍保留。
不同电脑之间的实际连接、UAC 和虚拟显示器安装尚未实测。

初始 `build/personal/20261001-111015` 包在编译后仅替换了引擎 DLL，界面快照与
RustDesk 自定义引擎不匹配；本机已复现 `Wrong full snapshot version` 和
`0xc0000409`，用户报告的 DLL 偏移对应 `abort()`。该初始包不应继续使用。
修正包位于 `build/personal/20261001-120041`：编译前安装完整配套引擎工具，
清除旧 AOT 快照的构建标记，打包前用 `check-personal-snapshot.py` 检查版本。
旧包检查失败，新包检查通过；新包实际 Dart VM 初始化成功，主窗口创建后运行
15 秒未崩溃。主窗口检查以隐藏窗口进行，未验证实际显示和交互。
新 EXE 的内嵌文件、ZIP 文件及目录包共 101 项已逐一核对一致。
目标 Win10 虚拟机仍需复测；本次不解决 Rust 1.92 构建的 Win7 兼容问题。

本轮启动修复只改变现有 `build-personal.ps1` 的个人版构建／打包路径，以保证
快照生成器与运行引擎一致；更新本说明记录验证边界，新增匹配检查脚本。
Rust／Dart 业务代码和原版构建路径未改动。

内置服务器默认值的新版包位于 `build/personal/20261001-134745`。三项个人版
回归检查通过；从编译后 DLL 的界面配置接口读取 ID、中继、API、Key，均与
上表一致。引擎实际初始化成功；服务器在线状态和跨电脑连接仍需实测。
本次修改范围为 `src/personal.rs` 的个人版默认选项初始化及其回归测试，
以及本说明；默认配置使用原有读取优先级，原版运行路径和共享配置代码未改动。

本轮构建环境改动集中在 `build-personal.ps1`：自动加载项目工具、检查所需原生库，
并向桥接生成器传入 LLVM 的绝对路径和它支持的日志级别。
新增 `personal-env.ps1` 和 `build-personal.cmd` 作为环境加载与双击入口。
构建生成的依赖锁文件变更已还原，SDK 内的兼容补丁仅保存在本地工具目录。

上一轮服务与语言精简完成后，输出目录实际只保留 `RustDeskPersonal.exe`
（24,819,200 字节）。四项个人版回归测试通过；Dart 界面分析没有错误，
保留原有警告。单文件内嵌的 101 个文件与本次暂存目录逐项一致，快照版本匹配，
实际 Flutter 引擎初始化成功；主窗口已创建并运行 15 秒未崩溃。
从本次 DLL 的配置接口读取，服务停止标志为 `N`，语言为 `zh-cn`，四项服务器
默认值与上表一致。主窗口验证使用隐藏窗口，未验证可见界面交互、托盘退出或
目标虚拟机的实际远控；Win7 兼容性不在本轮改动范围内。

## 现有路径的变更范围

- `Cargo.toml`、`build.py`：新增个人构建入口，原版 feature 选择保持原样。
- `src/lib.rs`、`src/core_main.rs`：仅个人构建加载 `src/personal.rs` 的设置。
- `libs/base/src/config/keys.rs`：新增个人版界面标识，沿用统一选项入口。
- `src/server/connection.rs`：个人构建拒绝被关闭的权限、忽略聊天并拒绝语音通话。
- `src/flutter.rs`、`src/flutter_ffi.rs`：个人构建阻止额外连接类型、录屏和隐私／屏蔽输入操作。
- `flutter/lib/consts.dart`、`common.dart`：读取个人版标识，拦截额外连接类型。
- `flutter/lib/common/widgets/peer_card.dart`、`toolbar.dart`：隐藏设备菜单和会话动作的精简项。
- `flutter/lib/desktop/pages/connection_page.dart`：隐藏额外连接入口和商业服务提示。
- `desktop_home_page.dart`：隐藏更新提示，同时保留安装入口与运行错误提示。
- `desktop_setting_page.dart`：隐藏精简项及更新选项，保留密码、网络和指定保留的功能设置。
- `install_page.dart`：隐藏远程打印安装项，保留主程序和虚拟显示器安装。
- `server_page.dart`：隐藏聊天及精简权限，保留文件传输页入口。
- `flutter/lib/desktop/widgets/remote_toolbar.dart`：隐藏聊天、通话、录屏及隐私菜单。

所有桌面界面分支由个人版标识控制；未启用 `personal` 时运行原有分支。
`hbb_common` 只初始化主仓库指定的提交，没有改动或升级子模块。

本轮服务、语言和旧版本清理的现有路径变更如下：

- `build-personal.ps1`：个人版输出改为固定单文件路径，校验成功后清理时间戳目录；这是自动删除旧版本所需的唯一构建路径变化。
- `src/personal.rs`：强制服务运行，添加中文默认值与不支持语言的回退规则；设置集中在个人版模块。
- `libs/base/src/config/keys.rs`：增加停止服务选项常量，供个人版初始化和界面后端使用。
- `src/ui_interface.rs`：个人版在进入平台停止服务流程之前拒绝停止请求，避免仅隐藏按钮仍可停止服务。
- `src/tray.rs`：个人版保留退出入口并将标题改为“退出”；退出回调沿用现有实现。
- `src/lang.rs`：个人版仅返回两种语言，翻译仅选择中文／英文；原版语言分支保留。
- `flutter/lib/common.dart`、`flutter/lib/main.dart`：个人版限制 Material 语言列表并明确默认语言，避免英文系统下控件仍使用系统语言。
- `flutter/lib/desktop/pages/desktop_setting_page.dart`：个人版隐藏服务开关，语言选择仅提供中文／英语。
- `flutter/lib/desktop/pages/connection_page.dart`：个人版隐藏手动启动服务入口，与固定运行状态一致。
- 本说明同步记录上述行为与验证边界；新增 `check-personal-package.py` 在删除旧版本之前验证内嵌包。

已逐项检查本轮修改范围，没有变更共享接口签名、共享配置结构、子模块提交或
其他功能路径。未启用 `personal` 时保留现有服务控制、语言解析和界面分支。

当前纯便携提权修改涉及以下现有文件和运行路径：

- `src/personal.rs`：设置原有禁用安装标志、固定关闭启动预提权，并增加对应公开配置／安装 API 的回归检查；这是启动提权和关闭安装界面的配置入口。
- `src/core_main.rs`：Windows 个人版普通启动创建同进程托盘；显式无服务启动跳过自动提权。其他命令和原版启动分支保留。
- `src/platform/windows.rs`：个人版安装 API 在写入系统之前返回拒绝；新增个人版创建托盘和退出函数，退出不卸载服务。
- `src/tray.rs`：仅 Windows 个人版允许专用线程创建事件循环，托盘退出调用个人版函数；原版事件循环和退出路径保留。
- 本说明更新使用方式、授权要求和系统限制。没有改动原版提权、管理员认证、IPC 握手或 SYSTEM 辅助进程的实现。

当前构建输出为 `build/personal/RustDeskPersonal.exe`（24,824,832 字节），
输出目录仅此一项。五项个人版回归测试通过；从编译后 DLL 读取禁用安装标志为
真，预提权选项为 `Y`，默认服务／语言／服务器设置正确。101 个内嵌文件核对
通过，实际 Flutter 引擎初始化成功。主窗口以 `--no-server` 隐藏运行 15 秒未
崩溃；此次启动检查未触发 UAC 或托盘，实际授权、托盘交互和远程 UAC 控制
需在目标电脑验证。逐项检查最终差异，没有引入新的共享状态、接口或依赖。
