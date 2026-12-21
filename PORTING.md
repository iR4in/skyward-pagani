# 一加 13T（`pagani` / PKX110）移植说明

这个分支把 [kirklin/skyward](https://github.com/kirklin/skyward) 0.6.1 的 recovery 做成能在
一加 13T 上用的一张镜像，并从 [congree-ci/skyward-sun](https://github.com/congree-ci/skyward-sun)
（同一台手机上另一支 fork）借来了几样它们自己加的功能。

## 机型

| | |
| --- | --- |
| 机型 | 一加 13T（PKX110，国行） |
| 代号 | `pagani`（机型）；平台 `sun`（SM8750，`ro.board.platform`） |
| 机型号 | `OP60F5L1`（`ro.product.device`，OPPO 的包按它认机） |
| 平台 | 骁龙 8 至尊版（SM8750） |
| 屏幕 | 6.32 英寸，1216 × 2640，560 dpi，圆角 154 px |
| 槽位 | A/B |
| 原厂版本 | `PKX110_16.0.3.502(CN01)`，Android 16（SDK 36），`ro.build.version.ota = PKX110_11.C.40_1400_202601281536` |

⚠️ 命名上的一处坑：`sun` 是**平台名不是机型名**（一加 13、13T、13s、Ace 5 Pro 都是 `sun`）。
`skyward-sun` 把 codename 写成了 `sun`，靠 `aliases` 里的 `OP60F5L1` 才认得出这台机器。
这里按机型写 `pagani`，把 `OP60F5L1`、`PKX110`、`ossi`（原厂 recovery 的构建名）放 `aliases`。

## 改了什么

### 1. 设备配置 `devices/pagani.toml`

全部取值来自这台手机自己报出来的（阶段 0 采集：`getprop`、`dumpsys`、`/sys`、`/vendor`）：

| 项 | 取值 |
| --- | --- |
| 代号 / 别名 | `pagani`；`OP60F5L1`、`PKX110`、`ossi` |
| 屏幕 | 1216 × 2640，560 dpi，6.32 英寸，圆角 154 |
| 触摸 | `oplus_bsp_synaptics_tcm2`（Synaptics S3910，绑在 `synaptics_tcm_spi` 上） |
| 振动 | `qcom-hv-haptics`，`t_lra_us` = 5882 **µs**，强度 0.25 / 0.75 |
| WLAN | `qca_cld3_peach_v2` + `rfkill`，固件在 `modem`，配置在 `/vendor/etc/wifi/peach_v2` |
| NFC / 安全元件 | `nxp-nci`，`/dev/nq-nci` 以 0660 交给 `nfc:nfc` |
| 电池 | 挂 `modem` 后启动 ADSP（`firmware.remoteprocs = ["adsp"]`），充电驱动才拿得到 PMIC GLINK |
| 密钥与校准 | `persist` → `/mnt/vendor/persist` |
| 温控 | `/vendor/bin/init.kernel.post_boot.sh` |
| 原厂 recovery | `recovery.supervisor = "phoenix_recovery"`：打包时从原厂 `init.rc` 删掉这个 critical 服务（它半小时后自重启并丢 misc 里的启动请求），原厂二进制保留 |
| 备份 / 清除 | `modemst1`、`modemst2`、`fsg`、`fsc`、`persist`；data 备份跳过安全世界目录 |

四个行为键都是 `devices/*.toml` 里的字段，默认值对别的机型无影响（本分支只留了 `devices/pagani.toml`，
上游那 22 个机型配置与其相关单测已删）：

- `[recovery] supervisor` —— 打包时要禁掉的原厂 critical service 名
- `[firmware] remoteprocs` —— 启动时要重起的 remoteproc（`adsp`）
- `[wlan] warm_at_startup` —— 开机后台预热 WLAN（约 20 秒）
- `[haptics] resonance_unit = "micros"` —— `t_lra_us` 是微秒（5882 → 170 Hz），不是十分之一 Hz

### 2. 原厂镜像 `stock/pagani/`

一加不公开 13T 的可下载全量包，所以从真机 `recovery_a` 读了一份整分区镜像（104 857 600 字节），
`zstd -19` 压缩（31 572 248 字节）并附 `recovery.img.sha256`
（`3a4559023b485e2a96844e6385c6eed674b145bc832f55a049a3a2a55096b823`）。
打包时以它为底包，CI 里会先解压再 `sha256sum --check`。

### 3. 上游修的 bug（两处）

`skyward-ui/src/app/mod.rs::row_part` 原来按画布高度裁要按键的行，可这台手机的高级页比屏幕高
（内容 2950 px / 屏 2640 px），按住靠下的行时 `crop` 会越界触发 `assert`。改成按「已持有的那一段」
和列宽裁，并加了 `row_part_tests`。`skyward-preview` 所以能从 abort 变成 354 张图全过。

另一处：`skyward-modules/src/lib.rs::source_dir` 把 `system_dlkm` 的模块目录写死成
`/system_dlkm/flatten/lib/modules`（小米那几台的布局），而这台 ColorOS 是 `/system_dlkm/lib/modules`，
于是 `rfkill.ko` 找不到、WLAN 起不来（真机报 `rfkill.ko is in none of [...]`）。改成先看在不在
`flatten/lib/modules`，在就照旧、不在就用分区自己的 `lib/modules`（`source_dir_at(root, …)` 可测，
两个布局都有单测）。

再一处：`skyward-modules` 解依赖时只在「请求的那个模块所在目录」里找依赖，可这台机的
`/vendor_dlkm/lib/modules/modules.dep` 把 `rfkill.ko` 写成 `/system/lib/modules/rfkill.ko`
（安装系统里的路径），文件其实在 `system_dlkm` 那块盘里 → 报 `rfkill.ko is listed in
/vendor_dlkm/lib/modules/modules.dep but missing`。改成：依赖去**所有**已配置的模块目录里找
（`resolve(dirs, names)` 纯函数可测，两个新单测），`modules.dep` 里的名字只用于查依赖关系。

### 4. CI

`.github/workflows/build.yml` 只构建 `pagani`：解压 `stock/pagani` + 校验 → `skyward-pack recovery`
→ 出 zip 并发布 artifact。`DEVICE: pagani`、`STOCK: "PKX110_16.0.3.502(CN01)"`。

### 5. 从 `skyward-sun` 借来的功能

- **FTP 文件服务器**（`crates/skyward-net/src/ftp.rs` + `crates/skyward/src/fileserver.rs`）：开机起在
  2121（被占就往上找），匿名、可写、根为内部存储；高级页显示 `ftp://<WLAN 地址>:<端口>`，
  没连网时显示「需先连接 WLAN」。地址不另存：渲染时从 WLAN 的状态里取，连上自动变。
- **虚拟 SD 卡**（`crates/skyward/src/virtualsd.rs` + `Place::VirtualSd`，挂到 `/rannkiSD`）：多系统
  工具箱在手机分区里划的共享区，有那分区才出现；能浏览/安装/备份/当 MTP 第二块存储，
  内部存储还锁着时它已经能用。MTP 为此支持一次挂多个存储（`crates/skyward-mtp`）。
- **装包机型多名字匹配**（`crates/skyward-install/src/package.rs::PhoneCheck`）：包里的
  `pre-device` 与「本机答得上的所有名字」比 —— `pagani`、`OP60F5L1`、`PKX110`、`ossi`，
  从镜像里的 `skyward/device.toml` 读，再补上运行中的 `ro.product.device`。
- **保留锁屏密码**（`crates/skyward/src/ui.rs` + `settings.rs`）：口令存 `/metadata/skyward/unlock`
  （0600，明文），开机带着它自动解密，解不开就删掉；解密页开关，设置页「安全」区能删除。
- **下拉控制中心**（`crates/skyward-ui/src/shade.rs` + `app/shade.rs`）：状态栏往下拉出整屏面板，
  亮度走 0.6.1 的 HLG 刻度，与设置页一致。
- **root 模块管理**（新 crate `crates/skyward-root` + `skyward/src/modules.rs` +
  `skyward-ui/src/app/modules.rs`）：读 Magisk / KernelSU / APatch 的模块、启停、标记移除、装 zip。

### 6. 参照 AERA Recovery 插件想法做的

- **设置备份**（设置页「设置备份」两行）：存 `/sdcard/Skyward/settings/<时间戳>.json`、读最新一份
  `Settings::read` → `apply`。
- **屏幕镜像**（`crates/skyward-net/src/mirror.rs` + `crates/skyward/src/mirror.rs`）：开机监听 8080 起，
  每次启动取 8 位 hex 令牌；浏览器打开 `http://<地址>:<端口>/?k=<令牌>` 看画面并点击（点击回传成
  `App::touch`）。没人看时不编码帧。
- **设备信息页**（`crates/skyward-ui/src/device.rs`）：CPU 各核频率与占用、内存、电池（电量/状态/温度/
  电流/电压/健康）、最热四个热区、存储、开机时长与版本，打开时每秒刷新。

## 没有搬的

- **ColorOS 在线更新**（sun 的 `coloros.rs` + `[update]` 配置）：这台机器的系统 OTA 已关，用不上。
- **恢复出厂时保留内部存储**：0.6.1 上游已经有了（`wipe` 页的 `keep_backups` 与 `Step::Media`）。

## 验证

- `cargo test --locked --workspace`：**1249 passed**；`cargo clippy --locked --workspace --all-targets -- -D warnings`
  （CI 还会跑 aarch64 的 `cargo ndk clippy` 与整机二进制构建）
- `skyward-preview --lang zh-CN`：**363 张**页面渲染，exit 0、无溢出告警
- 解包 CI 产物核对：`init.rc` 里 `phoenix_recovery` 只剩注释、原厂二进制还在、`skyward/device.toml`
  与 `devices/pagani.toml` 一致
- 与原厂 recovery 逐字节比对：文件头只差 `ramdisk_size`（52 539 137 → 74 370 955），原厂 705 个
  ramdisk 文件全在，只改 5 个（`init.rc`、`prop.default`、`default.prop`、`system/bin/recovery`、
  `system/bin/unzip`），尾部 `AVB0` footer 重新计算；镜像 104 857 600 字节 = 整分区，
  镜像 sha256 `99a62d54ac78b20ff315ba6bf423bbbc4db1ca6cae1969683cded7b446dcad15`
  （`a899e50` 与 `a05a569` 两次 CI 产出的镜像字节完全相同，只有文件名里的短 sha 不同）

息屏白屏闪一下：`skyward-ui/src/surface.rs::rest()` 在没有低功耗（`LP`）属性的面板上
直接 `turn_off()`（关 CRTC），13T 的面板在视频信号断掉那一下会白一闪。改为：没有 `LP` 时
把状态记为 `Resting` 但**不动硬件**（回到 `power=On` 时也不发属性），等 `REST` 秒后由
`turn_off()` 关 —— 也就是本该有的第二段时序。有 `LP` 的机型行为不变。

USB/adb：`skyward-sys::usb::set()` 在写 `sys.usb.config` 前先确认 `sys.usb.controller`；
为空（bootloader 没给 `ro.boot.usbcontroller`）时取 `/sys/class/udc/` 里那个控制器名写进去，
并在 kmsg 记一行 `the bootloader named no USB controller; using …`。
