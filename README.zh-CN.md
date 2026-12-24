# Skyward — 一加 13T（`pagani`）

[English](README.md) | 简体中文

只给一加 13T 做的 Skyward recovery，基于 [kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 改的。机型 PKX110（代号 `pagani`，平台 `sun`，骁龙 8 至尊版），系统为 ColorOS 16 / Android 16（SDK 36）。

## 目前的情况

已经刷到两个槽位，也在这台手机上启动过。高级页的 37 项自检全部通过；FTP 用 `curl.exe ftp://<地址>:2121/` 能列出内部存储；浏览器里打开过屏幕镜像、点过页面，旁边的终端敲 `ls` 也有输出；`/metadata/skyward` 下的 `unlock`、`settings.json` 和 `networks.json` 都已写入，权限是 `-rw------- root root`。

还没实际试过的是整机备份和恢复、双系统、模块的停用/移除/安装，以及内置浏览器。浏览器这边，开机时必须先加载 `msm_kgsl`（现在会加载），第一次打开还要联网下载运行时；这台手机已经缓存了 `/sdcard/Download/Skyward/runtime.xz`。

## 底包是 ColorOS 16.0.2.503，没有更新过

原厂 recovery 镜像取自这台手机的 `recovery_a`，版本是 ColorOS 16.0.2.503；手机没有更新过，底包也一直是这一版。一加不提供可以下载的全量包，所以只能用手机上读出来的整分区。

- `stock/pagani/recovery.img.zst`：`zstd -19` 压缩，31 572 248 字节
- `stock/pagani/recovery.img.sha256`：`3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`，镜像解压后 104 857 600 字节

CI 打包前会先解压并核对哈希。打出来的镜像和原厂相比只有文件头里的 `ramdisk_size` 不同；原厂 ramdisk 的文件一个没少，改动只有五个：`init.rc`（删掉 OPPO 的 `phoenix_recovery` 服务）、`prop.default`、`default.prop`、`system/bin/recovery`、`system/bin/unzip`。其余是 Skyward 自己的内容。

## 手机

| | |
| --- | --- |
| 机型 | 一加 13T，PKX110（国行） |
| 代号 | `pagani`，平台 `sun`（SM8750） |
| 别名 | `pagani`、`OP60F5L1`（`ro.product.device`）、`PKX110`、`ossi`（原厂 recovery 的构建名） |
| 屏幕 | 1216 × 2640，560 dpi，6.32 英寸，圆角 154 px |
| 槽位 | A/B |
| 系统 | ColorOS 16 / Android 16（SDK 36） |

## 设备配置

都在 `devices/pagani.toml` 里，每一项读数的出处见 [PORTING.md](PORTING.md)。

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

## 多了哪些功能

上游自带的不列了（双系统、锁屏解密、刷 zip 和镜像、adb sideload、备份恢复、文件管理、终端、adb 和文件传输、清除数据、换回原厂 recovery、搜索、关于本机）。这一分支另外加了：

- **FTP 文件服务器**：从 2121 端口往上找空位，匿名登录，根目录是内部存储；高级页会显示 `ftp://<地址>:<端口>`。
- **虚拟 SD 卡**：多系统工具箱划出来的分区，手机上有就挂到 `/rannkiSD`，可以浏览、从它安装、把备份放上去，也能在文件传输里当第二块存储，内部存储还锁着时就能用。
- **装包按所有名字校验**：zip 里的 `pre-device` 会跟 `pagani`、`OP60F5L1`、`PKX110`、`ossi` 逐个比较。
- **保留锁屏密码**：密码存在 `/metadata/skyward/unlock`（0600，明文），开机不用再输；解密页有开关，设置页可以删除。
- **记住 WLAN**：网络和密码会保留并自动连回（上游 0.6.1 已有）。
- **下拉控制中心**：从屏幕顶部往下拉。
- **root 方案模块**：读取、停用、移除和安装 Magisk / KernelSU / APatch 的模块。
- **内置浏览器**：使用 WPE WebKit，第一次打开时下载运行时（约 41 MB xz），跑在 chroot 里。
- **设置备份**：把设置存到内部存储，也能读回来。
- **屏幕镜像**：电脑浏览器打开 `http://<地址>:<端口>/?k=<令牌>`，能看到页面并点击。
- **网页终端**：镜像页旁边的终端（xterm.js），连接真正的 `/system/bin/sh` 和 PTY，全屏程序能跑，日志可以一键导出。
- **自检页**：高级页最后一行，37 项逐个检查设备节点、分区和工具，每项会写明失败时影响什么，只读。
- **设备信息**：CPU 占用和频率、内存、电池、温度、存储、开机信息。

## 使用前注意

备份放在 `/sdcard/Skyward/backups/<时间戳>/`，一次备份一个文件夹。`backup.toml` 最后写入，有它才算一次完整备份；归档是 `*.tar.000…` 分片，每项都带 sha256。恢复前会把选中的每一项完整校验一遍，校验不通过就不会写下去。在这之前还会核对机型、电量、有没有没合并的 A/B 更新、分区大小和 Android 版本。归档保留 uid/gid/mode 和 SELinux 标签，data 备份会跳过备份自己的目录。

adb 是不用授权的 root shell，拿到手机和线的人都能读存储。设置里的 adb 调试可以关掉，重启后仍然保持关闭；sideload、文件传输和 fastboot 不受影响。

FTP 匿名而且可写。data 解开、WLAN 拿到地址之后，它会自己在 2121 端口启动，没有开关。同一个网络里的人可以读取、修改和删除内部存储里的文件，包括备份，所以不要在人多的公共网络下把手机停在 recovery 里。

镜像页的令牌每次开机重新生成；链接背后是页面、点击、打字和一个 root shell，不要外传。

保留的锁屏密码以明文放在 `/metadata/skyward/unlock`（文件 0600，目录 0700）。不想保留的话，在解密页关掉开关，或者到设置页删除。

## 刷入

需要已经解锁 bootloader。zip 从 [Releases](https://github.com/iR4in/skyward-pagani/releases) 下载，或者从某次 CI 的 Artifacts 取，然后让手机进入 fastboot。

zip 文件名对应构建版本，里面的镜像是 `skyward-<版本>-pagani.img`。

```sh
unzip 'skyward-<版本>-pagani-*.zip'
fastboot flash recovery_a 'skyward-<版本>-pagani.img'
fastboot flash recovery_b 'skyward-<版本>-pagani.img'
fastboot reboot recovery
```

要回原厂 recovery：先 `zstd -d stock/pagani/recovery.img.zst -o stock.img`，对照 `recovery.img.sha256` 确认无误，再把 `stock.img` 刷进两个槽位。

## 构建

`.github/workflows/build.yml` 每次 push 只构建这一台：在宿主上跑 clippy 和测试，跑 aarch64 的 clippy，用 NDK 编译手机端二进制和打包器，解压并校验原厂镜像，然后执行 `skyward-pack recovery --stock stock/pagani/recovery.img --config devices/pagani.toml`，最后生成 zip。push 会留下一个 artifact，名字里带短 commit 和机型；推 `v<版本号>` 的 tag 才会发 Release。本地构建需要 Android NDK（r29）和 `cargo-ndk`，原厂镜像没有地方下载。

## 没做

ColorOS 系统更新没有接进来：`pagani.toml` 里没有 `[update]`，上游 0.6.1 也没有，所以「系统更新」页不会提供 ColorOS 更新。底包一直停在 ColorOS 16.0.2.503。

虚拟 SD 卡需要手机上确实有 `rannki` 分区（由多系统工具箱创建）。没有这个分区，那几个入口不会出现，只会在 kmsg 里留一行。

双系统需要单独的包：zip 里有 `system.toml`、`boot.img`、`rootfs.img`，以及可选的 `init_boot.img`。ColorOS 完整包不能当成第二个系统安装。

没有中文输入法，终端和浏览器里都是英文键盘。WLAN 开机预热需要 20 秒左右，没有加速。

## 致谢

Skyward 来自 [kirklin/skyward](https://github.com/kirklin/skyward)。这一分支用到的功能出自 [congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun)；屏幕镜像、设备信息页和设置备份参考了 AERA Recovery 的 `AERA-Plugins`（mirror、sysinfo、settings-backup）；网页终端内嵌 [xterm.js](https://xtermjs.org/)，MIT 许可，原文在 `crates/skyward-net/assets/LICENSE-xterm.txt`。本项目使用 AGPL-3.0，见 [LICENSE](LICENSE)。
