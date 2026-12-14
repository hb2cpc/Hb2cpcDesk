# Hb2cpcDesk

个人远程桌面客户端，基于 [RustDesk](https://github.com/rustdesk/rustdesk) 精简而来，
只支持 Windows x64 和 Linux x64，界面为内嵌的 Sciter UI（`personal-lite` 特性）。

## 构建

- Windows：在仓库根目录运行 `.\build-personal-lite.ps1`（或双击 `build-personal.cmd`），
  产物为 `build/personal/Hb2cpcDesk.exe`。
- Linux：`wsl -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh`，
  产物为 `build/personal/Hb2cpcDesk-linux-x64.deb`。

详细说明见 [docs/personal-build.md](docs/personal-build.md)，更新发布见
[docs/personal-updates.md](docs/personal-updates.md)。

## 目录

- `src/` 客户端与被控服务（`src/ui/` 为 Sciter 界面，`src/platform/` 为 Windows/Linux 平台代码）
- `libs/` 屏幕采集、输入、剪贴板、虚拟显示器、单文件打包等子库；`libs/hbb_common` 为上游子模块
- `res/` 图标、Linux 打包文件和 vcpkg 端口补丁

许可证见 [LICENCE](LICENCE)（AGPL-3.0）。
