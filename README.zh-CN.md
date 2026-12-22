# Skyward — 一加 13T（`pagani`）

[English](README.md) | 简体中文

[kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 的 fork，只为一台手机：一加 13T
（PKX110，代号 `pagani`，平台 `sun`，骁龙 8 至尊版），ColorOS 16 / Android 16（SDK 36）。

## 现在什么状态

刷进两个槽位了，真机上跑起来过。

高级页的自检 37 项现在全过。FTP 用 `curl.exe ftp://<地址>:2121/` 能列出内部存储。镜像页在
浏览器里能看能点，右边那个终端敲 `ls` 有反应。`/metadata/skyward` 下 `unlock`、
`settings.json`、`networks.json` 三个文件都写出来了，都是 `-rw------- root root`。

没动过的：整机备份和恢复、双系统、模块页的停用/移除/安装、内置浏览器。浏览器这条要多说一句，
它要开机加载 `msm_kgsl`（这个已经加进去了），第一次还得联网下运行时，这台机器上
`/sdcard/Download/Skyward/runtime.xz` 已经有了。

## 手机

| | |
| --- | --- |
| 机型 | 一加 13T，PKX110（国行） |
| 代号 | `pagani`，平台 `sun`（SM8750） |
| 它认的名字 | `pagani`、`OP60F5L1`（`ro.product.device`）、`PKX110`、`ossi`（原厂 recovery 的构建名） |
| 屏幕 | 1216 × 2640，560 dpi，6.32 英寸，圆角 154 px |
| 槽位 | A/B |
| 构建所针对的系统 | ColorOS 16 / Android 16（SDK 36），`PKX110_16.0.3.502(CN01)` |

## 底包是 ColorOS 16.0.2.503

一加没有能下载的全量包，底包只能是这台手机 `recovery_a` 读出来的整分区镜像，来自 ColorOS
16.0.2.503。

- `stock/pagani/recovery.img.zst`，`zstd -19`，31 572 248 字节
- `stock/pagani/recovery.img.sha256` —— `3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`，镜像本身 104 857 600 字节

CI 打包前先解压再对哈希。打出来的镜像跟原厂只差文件头里的 `ramdisk_size`。原厂 ramdisk 的文件
没少一个，改过的是 5 个：`init.rc`（删掉 OPPO 的 `phoenix_recovery` 服务）、`prop.default`、
`default.prop`、`system/bin/recovery`、`system/bin/unzip`。其余是 Skyward 自己加的。

## 配了什么

都在 `devices/pagani.toml`，每条读数从哪来写在 [PORTING.md](PORTING.md)。

| | |
| --- | --- |
| 触摸 | `oplus_bsp_synaptics_tcm2`（Synaptics S3910，走 SPI） |
| 振动 | `qcom-hv-haptics`，`t_lra_us` = 5882 µs（170 Hz） |
| WLAN | `qca_cld3_peach_v2` + `rfkill`（system_dlkm），固件在 `modem`，配置在 `/vendor/etc/wifi/peach_v2`，开机预热 |
| NFC / 安全元件 | `nxp-nci`，`/dev/nq-nci` 以 0660 交给 `nfc:nfc` |
| 电池 | 挂上 `modem` 之后起 ADSP，充电驱动才找得到 PMIC GLINK |
| 密钥与校准 | `persist` 挂到 `/mnt/vendor/persist` |
| 温控 | `/vendor/bin/init.kernel.post_boot.sh` |
| 原厂 recovery | 打包时把 `phoenix_recovery` 从原厂 `init.rc` 里删掉 |
| GPU | `msm_kgsl` 开机从 `/vendor_dlkm/lib/modules` 加载，浏览器（zink）要它造的 `/dev/kgsl-3d0` |
| 显示 | `low_power = false`，面板不进 LP2，息屏不闪 |
| 备份 / 清除 | `modemst1`、`modemst2`、`fsg`、`fsc`、`persist`，data 备份跳过安全世界的目录 |

## 加了什么

上游原有的不列了（双系统、锁屏解密、装 zip 和镜像、adb sideload、备份恢复、文件管理、终端、
adb 与文件传输、清除数据、换原厂 recovery、搜索、关于本机）。这一支多的：

| | |
| --- | --- |
| FTP 文件服务器 | 从 2121 往上找空端口，匿名，根是内部存储；高级页显示 `ftp://<地址>:<端口>` |
| 虚拟 SD 卡 | 多系统工具箱的分区，手机上有就挂到 `/rannkiSD`，能浏览、从它安装、把备份存上去，也在文件传输里当第二块存储（内部存储还锁着时也能用） |
| 装包按所有名字校验 | zip 里的 `pre-device` 跟 `pagani`、`OP60F5L1`、`PKX110`、`ossi` 逐个比 |
| 保留锁屏密码 | 密码存在 `/metadata/skyward/unlock`（0600，明文），开机不用再输；解密页有开关，设置页能删 |
| 记住 WLAN | 网络和密码会留着自动连回（上游 0.6.1 就有） |
| 下拉控制中心 | 从屏幕顶部往下拉 |
| root 方案模块 | 读、停用、移除、安装 Magisk / KernelSU / APatch 的模块 |
| 内置浏览器 | 首次使用下载 WPE WebKit 运行时（约 41 MB xz），跑在 chroot 沙箱里 |
| 设置备份 | 把设置存到内部存储，也能读回来 |
| 屏幕镜像 | 电脑浏览器开 `http://<地址>:<端口>/?k=<令牌>`，能看页面也能点 |
| 网页终端 | 镜像页右边那个终端（xterm.js），真 `/system/bin/sh` 加 PTY，全屏程序能跑，日志一键导出 |
| 自检页 | 高级页最后一行，37 项逐个读设备节点、分区和工具，每行写「坏了影响什么」，只读不改 |
| 设备信息 | CPU 占用与频率、内存、电池、温度、存储、开机信息 |

## 几样要当心的

备份放 `/sdcard/Skyward/backups/<时间戳>/`，一次备份一个文件夹。`backup.toml` 最后写，有它才算
完整；归档是 `*.tar.000…` 分片，每项记 sha256。恢复之前会把选中的每一项整份验一遍，对不上就
不往下写。再往前还核对机型、电量、有没有没合并的 A/B 更新、分区大小和 Android 版本。归档里带
uid/gid/mode 和 SELinux 标签，data 备份会跳过备份自己那个目录。

adb 是不用授权的 root shell，谁拿着手机和线都能读存储。设置里的 adb 调试能关，重启之后还是
关着；sideload、文件传输和 fastboot 不受影响。

FTP 匿名，而且能写。data 一解开、WLAN 有了地址，它就在 2121 自己起来，没有开关。同一个网段
的人能读、能写、能删内部存储里的东西，备份也在里面。公共 WLAN 下别把手机停在 recovery 里。

镜像页的令牌每次开机重生成，链接进去之后就是页面、点击、打字和一个 root shell，别外传。

保留的锁屏密码是明文，在 `/metadata/skyward/unlock`（文件 0600，目录 0700）。不想留就在解密页
把开关关掉，或者到设置页删掉。

## 刷入

已解锁 bootloader 才能刷。zip 从 [Releases](https://github.com/iR4in/skyward-pagani/releases)
下，或者从某次 CI 的 Artifacts 里取，手机进 fastboot。

zip 名字带构建用的版本号，里面的镜像是 `skyward-<版本>-pagani.img`。

```sh
unzip 'skyward-…-pagani-PKX110_16.0.3.502(CN01).zip'
fastboot flash recovery_a 'skyward-…-pagani.img'
fastboot flash recovery_b 'skyward-…-pagani.img'
fastboot reboot recovery
```

回原厂 recovery：`zstd -d stock/pagani/recovery.img.zst -o stock.img`，对一下
`recovery.img.sha256`，再把 `stock.img` 刷进两个槽位。

## 构建

`.github/workflows/build.yml` 每次 push 只构建这一台：宿主上跑 clippy 和测试，aarch64 的
clippy，用 NDK 编译手机端二进制和打包器，解压并校验原厂镜像，`skyward-pack recovery --stock
stock/pagani/recovery.img --config devices/pagani.toml`，出 zip。push 留下一个名为
`skyward-<短 sha>-pagani-PKX110_16.0.3.502(CN01).zip` 的 artifact，推 `v<版本号>` 的 tag 才发
Release。本地自己编要 Android NDK（r29）和 `cargo-ndk`，原厂镜像没地方下。

## 没做

ColorOS 系统更新没搬，`pagani.toml` 里没有 `[update]`，上游 0.6.1 也没有，所以「系统更新」页
不会给你 ColorOS 的更新。

虚拟 SD 卡要手机真有 `rannki` 分区（多系统工具箱建的）。没有那个分区，那几个入口就不出现，
只在 kmsg 里留一行。

双系统要专门的包：zip 里 `system.toml`、`boot.img`、`rootfs.img`，可选 `init_boot.img`。
ColorOS 全量包不能当第二系统装。

中文输入法没有，终端和浏览器都是英文键盘。WLAN 开机预热要 20 秒左右，没加速。

## 致谢

Skyward 是 [kirklin/skyward](https://github.com/kirklin/skyward)。这一支借来的功能出自
[congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun)；屏幕镜像、设备信息页和设置
备份是照 AERA Recovery 的 `AERA-Plugins`（mirror、sysinfo、settings-backup）那三个插件想的；
网页终端嵌了 [xterm.js](https://xtermjs.org/)，MIT，许可原文在
`crates/skyward-net/assets/LICENSE-xterm.txt`。AGPL-3.0，见 [LICENSE](LICENSE)。
