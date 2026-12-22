# Skyward — 一加 13T（`pagani`）

[English](README.md) | 简体中文

[kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 的分支，只为一部手机构建 Skyward
recovery：**一加 13T**（PKX110，代号 `pagani`，平台 `sun`，骁龙 8 至尊版），系统 ColorOS 16 /
Android 16（SDK 36）。

## 已经在这台手机上跑过

镜像刷进了两个槽位、真机跑起来了。实测过的：

- **自检页 37 项全绿**：面板与背光、显示卡、触摸、振动、电池、温度、输入事件、GPU（`kgsl-3d0`）、
  dma-heap、ADSP、RTC、WLAN 模块与网卡、内核模块、USB 的 adb 与文件传输、UDC、内部存储、分区、
  `persist` / `metadata` / `firmware` / `system` 挂载、device-mapper、loop、文件系统工具、binder、
  NFC 安全元件、SELinux、已存锁屏、root 模块目录、三个工具
- **FTP 文件服务器**：`curl.exe ftp://<手机地址>:2121/` 能列出内部存储，可上传下载
- **屏幕镜像与网页终端**：浏览器里看得到页面、点得动、打得进字；右侧终端跑的是真
  `/system/bin/sh`，日志能一键导出
- **系统功能**：显示与亮度、触摸、振动、WLAN 联网、USB 的 adb 与文件传输
- **留在 `/metadata/skyward` 的东西**：`unlock`、`settings.json`、`networks.json` 都写出来了，
  三个都是 `-rw------- root root`

还没在真机上点过（代码读过、单测有，但没实测）：整机备份与恢复、双系统（手上没有第二系统的包）、
root 模块页的停用/移除/安装、内置浏览器（要 `msm_kgsl` 已加载；首次运行时需联网下载，本机
`/sdcard/Download/Skyward/runtime.xz` 已缓存）。

## 这台手机

| | |
| --- | --- |
| 机型 | 一加 13T，PKX110（国行） |
| 代号 | `pagani`；平台是 `sun`（SM8750） |
| 它答得上的名字 | `pagani`、`OP60F5L1`（`ro.product.device`）、`PKX110`、`ossi`（原厂 recovery 的构建名） |
| 构建所针对的系统 | ColorOS 16 / Android 16（SDK 36），`PKX110_16.0.3.502(CN01)` |
| 屏幕 | 1216 × 2640，560 dpi，6.32 英寸，圆角 154 px |
| 槽位 | A/B |

## 底包是 ColorOS 16.0.2.503

一加不发布打包工具能读出 `recovery` 分区的包，所以底包是从**这台手机的 `recovery_a`** 读出来的
整分区镜像 —— 它来自 ColorOS 16.0.2.503：

- `stock/pagani/recovery.img.zst` —— 该分区，`zstd -19`，31 572 248 字节
- `stock/pagani/recovery.img.sha256` —— `3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`（镜像 104 857 600 字节，是一整个分区）

CI 在打包前解压它并校验这个哈希。跟原厂镜像相比，打出来的镜像文件头只差 `ramdisk_size`；
原厂 ramdisk 的每个文件都在，只有 5 个被改：`init.rc`（OPPO 的 `phoenix_recovery` 服务被删）、
`prop.default`、`default.prop`、`system/bin/recovery`（就是 Skyward 自己）和 `system/bin/unzip`；
其余新增的都是 Skyward 需要的文件。

## 为这台手机配了什么

`devices/pagani.toml`，全部来自这台手机自己报出来的东西，读数与出处见 [PORTING.md](PORTING.md)。

| | |
| --- | --- |
| 触摸 | `oplus_bsp_synaptics_tcm2`（Synaptics S3910，走 SPI） |
| 振动 | `qcom-hv-haptics`，`t_lra_us` = 5882 µs（170 Hz） |
| WLAN | `qca_cld3_peach_v2` + `rfkill`（system_dlkm），固件在 `modem`，配置在 `/vendor/etc/wifi/peach_v2`，开机就预热 |
| NFC / 安全元件 | `nxp-nci`，`/dev/nq-nci` 以 0660 交给 `nfc:nfc` |
| 电池 | 挂上 `modem` 后启动 ADSP，充电驱动才找得到 PMIC GLINK |
| 密钥与校准 | `persist` 挂到 `/mnt/vendor/persist` |
| 温控 | `/vendor/bin/init.kernel.post_boot.sh` |
| 原厂 recovery | 打包时把 `phoenix_recovery` 从原厂 `init.rc` 里删掉 |
| GPU | `msm_kgsl` 开机从 `/vendor_dlkm/lib/modules` 加载；浏览器（zink）要它造的 `/dev/kgsl-3d0` |
| 显示 | `low_power = false`：面板不进 LP2，息屏不闪 |
| 备份 / 清除 | `modemst1`、`modemst2`、`fsg`、`fsc`、`persist`；data 备份跳过安全世界的目录 |

## 功能

上游有的：双系统（第二个系统放在 data 分区里）、用锁屏密码解密、装 zip 和镜像（也支持
`adb sideload`）、备份恢复系统/应用/照片/IMEI、文件管理、终端、文件传输与 adb、清除数据、
替换原厂 recovery、搜索、关于本机。

这一支加的：

| | |
| --- | --- |
| FTP 文件服务器 | 从 2121 往上找空端口，匿名，根是内部存储；高级页显示 `ftp://<地址>:<端口>` |
| 虚拟 SD 卡 | 多系统工具箱的分区，手机上有就挂到 `/rannkiSD`：浏览、从它安装、把备份存上去，并在文件传输里当第二块存储——内部存储还锁着时也能用 |
| 装包按所有名字校验 | zip 里的 `pre-device` 会跟 `pagani`、`OP60F5L1`、`PKX110`、`ossi` 逐个比 |
| 保留锁屏密码 | 密码存在 `/metadata/skyward/unlock`（0600，明文），开机不用再输；解密页有开关，设置页能删掉 |
| 记住 WLAN | 网络和密码会保留并自动连回（上游 0.6.1 已有） |
| 下拉控制中心 | 从屏幕顶部往下拉 |
| root 方案模块 | 读取、启用/停用、移除、安装 Magisk / KernelSU / APatch 的模块 |
| 内置浏览器 | 首次使用时下载 WPE WebKit 运行时（约 41 MB xz），跑在 chroot 沙箱里 |
| 设置备份 | 把设置存到内部存储，并读回来 |
| 屏幕镜像 | 电脑浏览器打开 `http://<地址>:<端口>/?k=<令牌>`：能看页面、也能点 |
| 网页终端 | 镜像页右侧的内嵌终端（xterm.js），真 `/system/bin/sh` + PTY，全屏程序可用，日志能一键导出 |
| 自检页 | 高级页最后一行：37 项逐项读设备节点、分区与工具，每行写清「坏了影响什么」，只读不改 |
| 设备信息 | CPU 占用与频率、内存、电池、温度、存储、开机信息 |

## 数据与安全

- **备份的完整性**：一次备份是 `/sdcard/Skyward/backups/<时间戳>/` 一个文件夹，里面
  `backup.toml`（最后写，有它才算完整）加分片归档 `*.tar.000…`，每一项记 sha256。**恢复前会把
  选中的每一项整份校验**，对不上就不写；还先核对机型、电量、未合并的 A/B 更新、分区大小、
  Android 版本。归档里带 uid/gid/mode 与 SELinux 标签，data 备份会跳过备份自己的目录。
- **adb 是不需授权的 root shell**：谁拿着手机和线，在它处于 recovery 时都能读到存储。设置里的
  **adb 调试** 可以关掉，且重启后仍关着；`adb sideload`、文件传输和 fastboot 不受影响。
- **FTP 是匿名的，而且可写**：data 一解开、WLAN 拿到地址，它就在 2121 起起来，**没有开关**。
  同网段的人能读写乃至删除内部存储里的文件（包括备份）。别在公共 WLAN 下把手机停在 recovery
  里；把 WLAN 断掉就没人连得上。
- **屏幕镜像**用一次性令牌 `?k=<8 位十六进制>`，每次开机重生成；令牌后面是页面、点击、打字和
  一个 root shell，所以那串链接别外传。
- **保留的锁屏密码是明文**，在 `/metadata/skyward/unlock`（文件 0600，目录 0700）；不想要就用
  解密页的开关关掉、或设置页删掉。

## 刷入

需要已解锁的 bootloader。从 [Releases](https://github.com/iR4in/skyward-pagani/releases)
下载 zip（或取某次 CI 运行的 Artifacts），手机在 fastboot 模式下：

zip 的名字带构建用的版本号，里面的镜像是 `skyward-<版本>-pagani.img`。

```sh
unzip 'skyward-…-pagani-PKX110_16.0.3.502(CN01).zip'
fastboot flash recovery_a 'skyward-…-pagani.img'
fastboot flash recovery_b 'skyward-…-pagani.img'
fastboot reboot recovery
```

想回原厂 recovery：`zstd -d stock/pagani/recovery.img.zst -o stock.img`（对一下
`recovery.img.sha256`），再把 `stock.img` 刷进两个槽位。

## 构建

`.github/workflows/build.yml` 每次 push 只构建这一部手机：宿主上的 clippy 与测试、aarch64 的
clippy、用 NDK 编译手机端二进制和打包器，然后解压并校验原厂镜像，`skyward-pack recovery
--stock stock/pagani/recovery.img --config devices/pagani.toml`，最后出 zip。push 会留下名为
`skyward-<短 sha>-pagani-PKX110_16.0.3.502(CN01).zip` 的 artifact；推 `v<版本号>` 的 tag 才发布
Release。手动构建需要 Android NDK（r29）和 `cargo-ndk`；没有可下载的原厂镜像。

## 没做的

- **ColorOS 系统更新**：这一支没搬（`devices/pagani.toml` 里没有 `[update]`），上游 0.6.1 也没有；
  「系统更新」页因此不提供 ColorOS 更新。
- **虚拟 SD 卡**要手机上真有 `rannki` 分区（多系统工具箱建的）。没有这个分区时那几个入口都不
  出现，只在 kmsg 里写一行——这是设计，不是故障。
- **双系统**要一个专门的包：zip 里 `system.toml`、`boot.img`、`rootfs.img`，可选 `init_boot.img`；
  ColorOS 全量包不能直接当第二系统装。
- **中文输入法**没有（终端和浏览器都是英文键盘）；**WLAN 开机预热**约 20 秒，没做加速。

## 致谢与许可

Skyward 是 [kirklin/skyward](https://github.com/kirklin/skyward)。这一支借来的功能来自
[congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun)；屏幕镜像、设备信息页和设置
备份参照了 AERA Recovery 的 `AERA-Plugins`（mirror、sysinfo、settings-backup）的想法；网页终端
内嵌 [xterm.js](https://xtermjs.org/)（MIT，许可原文在 `crates/skyward-net/assets/LICENSE-xterm.txt`）。
GNU Affero 通用公共许可协议 3.0 —— 见 [LICENSE](LICENSE)。
