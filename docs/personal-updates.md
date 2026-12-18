# Hb2cpcDesk 域名与更新发布

## 1. 先解析域名，再分发客户端

在 `hb2cpc.top` 实际使用的权威 DNS 服务商核对根域名和更新站点的记录。使用腾讯云 DNSPod 时可参考
[设置 A 记录](https://docs.dnspod.cn/dns/help-a/)。

| 主机记录 | 类型 | 线路 | 记录值 | TTL |
| --- | --- | --- | --- | --- |
| @ | A | 默认 | ID 和中继服务器的公网 IPv4 | 默认 |
| remote | A | 默认 | HTTPS 更新站点的公网 IPv4 | 默认 |

使用普通 DNS 解析，关闭该记录的 HTTP 代理或 CDN 加速。仅当 IPv6 也能提供相同服务时才配置 AAAA。
从外部网络分别运行 `nslookup hb2cpc.top` 和 `nslookup remote.hb2cpc.top`，核对结果。两项服务可以使用同一台腾讯云实例。

在 CVM 安全组或轻量应用服务器防火墙、操作系统防火墙以及容器端口映射中核对下列入站端口。
已有按 IP 正常运行的 hbbs、hbbr 可以继续使用，保留现有密钥和数据卷。

| 服务 | 默认端口 |
| --- | --- |
| hbbs | TCP 21115、21116 和 UDP 21116 |
| hbbr | TCP 21117 |
| HTTPS 更新站点 | TCP 443 |

桌面客户端无需网页客户端的 21118、21119。详见 [RustDesk 端口说明](https://rustdesk.com/docs/zh-cn/self-host/rustdesk-server-oss/aapanel/)。
如果 hbbs 的启动配置通过 `-r` 指定了旧 IP，建议在维护窗口将该公告地址改为
`hb2cpc.top:21117`，其他参数保持不变。先确认 DNS 可用，再重启涉及的服务。

客户端默认 ID 服务器为 `hb2cpc.top`，中继服务器跟随 ID 服务器，不加协议或路径。API 服务器和 Key 默认留空。
已显式保存其他服务器的设备继续使用保存值，需要切换时在设置中修改。用外网设备实际测试 ID 登录与中继连接，TCP 连通测试无法验证 UDP 注册。
Key 留空时，客户端改用 RustDesk 官方公钥校验服务器。若 hbbs 强制校验 Key，注册和连接会因 Key 不匹配而失败。
若不强制校验，连接可以建立，但客户端无法核实对端身份，会话不做端到端加密。需要加密时，在设置中填入 hbbs 的公钥（数据目录下 `id_ed25519.pub` 的内容）。

### 检查当前服务器

从个人轻量版 1.0.1 起，保存配置后点击主窗口右上角的「就绪」或「未就绪」即可测试。
程序并行检查两项地址，显示主机名、端口、本机解析结果和耗时，单项最长等待 6 秒。
使用应用内代理时由代理连接，界面会标明代理。系统代理的虚拟 DNS 可能返回 `198.18.x.x` 一类地址。

- ID 测试向配置的 TCP 端口发送 RustDesk 的 NAT 测试请求，收到相应的协议回复才通过。此测试不注册设备，也不验证 Key 或 UDP 心跳。
- 中继测试检查 TCP 端口是否接受连接。实际转发还需要两台设备建立中继会话。局域网直连成功无法证明中继可用。
- 如果拼错的子域名也能连接，检查权威 DNS 中的 `*` 记录。参见 [DNSPod 泛解析说明](https://docs.dnspod.cn/dns/pan-analysis/)。
  要验证失败提示，可临时把其中一项设为本机确认没有服务监听的 `127.0.0.1:1`，保存后再次测试，随后恢复原地址。
  请在本地可操作的测试机上进行，避免改动唯一的远程访问通道。

## 2. 配置静态下载目录

只更换 ID 和中继服务器地址时，完成第一步即可。检查更新另需 HTTPS。
若使用中国大陆云服务器提供下载站点，请先按[腾讯云备案指引](https://cloud.tencent.com/document/product/243/39038)核对域名备案和接入状态。
为 `remote.hb2cpc.top` 配置受信任的有效证书，可参考[腾讯云 Nginx 部署文档](https://cloud.tencent.com/document/product/400/35244)。

在对应域名的 Nginx HTTPS `server` 块内加入下面的配置。示例以 `/srv/www` 为站点根目录。

```nginx
location ^~ /hb2cpcdesk/ {
    root /srv/www;
    autoindex off;
    add_header Cache-Control "no-cache" always;
    try_files $uri =404;
}
```

使用 `nginx -t` 检查后重载。站点须直接返回文件和 HTTP 200，客户端拒绝重定向、证书错误和无效签名。
只上传发布目录里的清单和对应安装包。更新包可以被知道地址的人下载，关闭目录索引无法限制访问。
**当前个人版有共用的预设固定密码，公开分发前请先移除共用密码并为各设备分别设置密码。**

## 3. 在开发电脑上准备更新

首次包含检查更新功能的版本需手动分发。个人版独立版本写在 `res/personal/version.txt`，初始为 `1.0.0`。
每次发布先升高三段式版本号，例如 `1.0.1`，并在 `res/personal/changelog.md` 最上面加一段该版本的更新日志，再重新构建需要发布的平台。保留 RustDesk 的协议版本和 DEB 包原有的版本规则。

在项目根目录运行下列命令。只发布一个平台时执行对应的两条命令即可。

```powershell
.\build-personal.cmd
python .\publish-personal.py .\build\personal\Hb2cpcDesk.exe --notes "本次 Windows 版的更新内容"

wsl.exe -d Ubuntu-22.04 -- bash /mnt/f/Projects/Hb2cpcDesk/build-personal-linux.sh
python .\publish-personal.py .\build\personal\Hb2cpcDesk-linux-x64.deb --notes "本次 Linux 版的更新内容"
```

发布脚本使用 Python 3 和 OpenSSL 3，支持 Git for Windows 附带的 OpenSSL。
签名私钥在开发电脑的 `%USERPROFILE%\.hb2cpcdesk\update-ed25519.pem`。请加密离线备份，勿上传到服务器或提交到仓库。
对应公钥为 `res/personal/update.pub`。这对密钥独立于远控服务 Key 和 HTTPS 证书。
如果遗失私钥，需要通过可信渠道手动分发带新公钥的客户端。

发布脚本只生成本地文件。将 `build/publish/hb2cpcdesk/` 下对应平台的文件上传到
`/srv/www/hb2cpcdesk/`，保留平台子目录。每次先上传带版本号的 EXE 或 DEB，最后替换对应的 `latest.json`。
清单内的 payload 是签名覆盖的原始字符串，不要手动编辑。新版本使用新文件名，发布成功后清理本地旧版副本。

## 4. 验证

```powershell
curl.exe --fail https://remote.hb2cpc.top/hb2cpcdesk/windows-x64/latest.json
curl.exe --fail https://remote.hb2cpc.top/hb2cpcdesk/linux-x64/latest.json
```

在「设置 → 关于」点击「检查更新」。相同或更旧版本显示已是最新，较新版本显示说明、大小和下载按钮。
启动检查默认开启，24 小时内最多自动请求一次，手动检查可随时执行。只请求对应平台的静态文件。
下载时验证签名所覆盖的大小与 SHA-256，成功后保存到系统下载目录，若未配置下载目录则使用用户主目录。不会覆盖同名文件。

Windows 先结束会话，从托盘退出，确认服务停止后用新版替换原 EXE，保留原名和路径，再启动并验证可连接。
若只有当前远控通道可用，请等有本地操作人或备用连接后再退出。Linux 用系统安装器打开已验证的 DEB。
客户端不会自动执行下载的文件、接管系统服务或回滚。PE 原生窗口没有更新入口。
