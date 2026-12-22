# Skyward — 一加 13T（`pagani`）

[English](README.md) | 简体中文

[kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 的分支，只为一部手机构建
Skyward recovery：**一加 13T**（PKX110，代号 `pagani`，平台 `sun`，骁龙 8 至尊版），
系统 ColorOS 16 / Android 16（SDK 36）。

## 这台手机

| | |
| --- | --- |
| 机型 | 一加 13T，PKX110（国行） |
| 代号 | `pagani`；平台是 `sun`（SM8750） |
| 它答得上的名字 | `pagani`、`OP60F5L1`（`ro.product.device`）、`PKX110`、`ossi`（原厂 recovery 的构建名） |
| 构建所针对的系统 | ColorOS 16 / Android 16（SDK 36），`PKX110_16.0.3.502(CN01)` |
| 屏幕 | 1216 × 2640，560 dpi，6.32 英寸，圆角 154 px |
| 槽位 | A/B |

## 底包就是这台手机自己的 recovery

一加不发布打包工具能读出 `recovery` 分区的包，所以镜像是用**这台手机读出来的**
recovery 分区做的底：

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
| 备份 / 清除 | `modemst1`、`modemst2`、`fsg`、`fsc`、`persist`；data 备份跳过安全世界的目录 |
| GPU | `msm_kgsl` 开机从 `/vendor_dlkm/lib/modules` 加载；浏览器（zink）要它的 `/dev/kgsl-3d0` |
| 显示 | `low_power = false`：面板不进 LP2，息屏不闪 |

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
| 设备信息 | CPU 占用与频率、内存、电池、温度、存储、开机信息 |
| 自检页 | 高级页最后一行：37 项逐项读设备节点、分区与工具，每行写清「坏了影响什么」，只读不改 |
| 网页终端 | 屏幕镜像页右侧的内嵌终端（xterm.js），真 `/system/bin/sh` + PTY，全屏程序可用，日志可一键导出 |

## 刷入

需要已解锁的 bootloader。从 [Releases](https://github.com/iR4in/skyward-pagani/releases)
下载 zip（或取某次 CI 运行里的 Artifacts），手机在 fastboot 模式下：

zip 的名字带构建用的版本号，里面的镜像是 `skyward-<版本>-pagani.img`。

```sh
unzip 'skyward-…-pagani-PKX110_16.0.3.502(CN01).zip'
fastboot flash recovery_a 'skyward-…-pagani.img'
fastboot flash recovery_b 'skyward-…-pagani.img'
fastboot reboot recovery
```

想回原厂 recovery：`zstd -d stock/pagani/recovery.img.zst -o stock.img`（对一下
`recovery.img.sha256`），再把 `stock.img` 刷进两个槽位。

Skyward 里的 adb 是不需要授权的 root shell：谁拿着手机和线，在它处于 recovery 时都能读到存储。
设置里的 **adb 调试** 可以关掉它，且重启后仍然关着；`adb sideload`、文件传输和 fastboot 不受影响。

## 构建

`.github/workflows/build.yml` 每次 push 只构建这一部手机：宿主上的 clippy 与测试、aarch64 的
clippy、用 NDK 编译手机端二进制和打包器，然后解压并校验原厂镜像，`skyward-pack recovery
--stock stock/pagani/recovery.img --config devices/pagani.toml`，最后出 zip。push 会留下名为
`skyward-<短 sha>-pagani-PKX110_16.0.3.502(CN01).zip` 的 artifact；推 `v<版本号>` 的 tag 才发布
Release。手动构建需要 Android NDK（r29）和 `cargo-ndk`；没有可下载的原厂镜像。

## 还没在真机上试过

镜像是 CI 编出来、通过检查、并与原厂 recovery 逐字节比对过的，但还没有在手机上跑过。
[PORTING.md](PORTING.md) 里写了配置背后每一条读数，以及还得在真机上验证什么。

## 致谢与许可

Skyward 是 [kirklin/skyward](https://github.com/kirklin/skyward)。这一支承接下来的功能来自
[congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun)；屏幕镜像、设备信息页和设置备份
参照了 AERA Recovery 的 `AERA-Plugins`（mirror、sysinfo、settings-backup）的想法。
GNU Affero 通用公共许可协议 3.0 —— 见 [LICENSE](LICENSE)。
