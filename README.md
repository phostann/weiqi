# 微憩 · Weiqi

一个本地优先的桌面健康提醒工具，按节奏提醒你远眺护眼、起身走动和喝水。应用基于 **Tauri 2 + Rust** 构建，前端使用 **React 18 + esbuild**，设置保存在本机，不依赖账号或云端服务。

当前版本：`0.3.6`（与 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 保持一致）

## 功能

- **三类健康提醒**
  - 远眺护眼：默认每 20 分钟提醒一次，休息 20 秒
  - 起身走动：默认每 45 分钟提醒一次，建议 3 分钟
  - 定时喝水：默认每 60 分钟提醒一次，每日目标 8 杯
- **提醒联动规则**
  - 完成一次起身走动会同时重置远眺计时（走动时眼睛已得到休息），并取消走动期间排队的远眺提醒
  - 喝水完全独立：不重置远眺/走动，也不被远眺/走动重置
  - 应用自身为休息关屏/亮屏不会触发“亮屏后重新计时”，仅用户手动操作显示器才生效
- **主控制面板**
  - 状态总览：下一次提醒圆环、三类提醒倒计时、逐项开关、测试提醒、今日完成次数、手动加一杯水
  - 提醒设置：间隔、时长、每日目标、提示音试听、亮屏后重新计时、启动时打开主界面、开机自动启动
  - 全局暂停/继续、重置全部计时
- **独立提醒窗口**
  - 透明、无边框、置顶显示
  - 远眺与走动提醒不会自动计时：点击“开始”后关闭显示器并开始倒计时
  - 远眺倒计时结束自动亮屏；走动倒计时结束不自动亮屏
  - 提供“完成”“稍后 5 分钟”“稍后 10 分钟”操作
  - 右上角关闭按钮：表示本次动作在提醒前已完成，关闭后直接进入下一轮计时
  - 多个提醒同时到期时进入统一队列，一次只显示一个
- **系统托盘**
  - 打开主面板、立即触发三类提醒、重置全部计时、退出应用
  - 关闭主窗口时默认隐藏到托盘，不会直接退出
- **Windows 屏幕状态联动**
  - 息屏时暂停计时，亮屏后按设置继续或重新计时
  - 该能力依赖 Windows power notification，非 Windows 平台为空实现

## 技术栈

| 层次 | 技术 |
| --- | --- |
| 桌面壳 | Tauri 2、Rust 2021 |
| 前端 | React 18、React DOM、Tabler Icons React |
| 构建 | esbuild（无 Vite dev server / HMR） |
| 后端依赖 | `tauri`、`tauri-plugin-autostart`、`serde`、`serde_json`、Windows crate |
| 权限 | Tauri v2 capability：`core:default` + autostart 相关权限 |

## 目录结构

```text
.
├── package.json                  # npm 依赖与脚本
├── package-lock.json             # npm 锁定文件
├── scripts/
│   └── prepare-dist.mjs          # 清理并准备 dist/
├── src/
│   ├── index.html                # Tauri 加载的页面入口
│   ├── main.jsx                  # 当前 React 应用入口
│   ├── main.js                   # 旧版 DOM 实现，当前构建不使用
│   ├── styles.css                # 当前样式源
│   ├── bundle.js                 # esbuild 生成物（已忽略）
│   ├── bundle.css                # esbuild 生成物（已忽略）
│   └── assets/shoelace/          # 旧版静态资源残留
└── src-tauri/
    ├── tauri.conf.json           # 应用、窗口、打包与图标配置
    ├── Cargo.toml                # Rust 依赖
    ├── Cargo.lock                # Rust 依赖锁定文件
    ├── build.rs                  # tauri-build
    ├── capabilities/default.json # Tauri v2 权限配置
    ├── icons/                    # 应用图标
    ├── gen/                      # Tauri 生成目录
    └── src/
        ├── main.rs               # Tauri 命令、计时器、托盘、窗口逻辑
        └── monitor.rs            # Windows 息屏/亮屏监听
```

## 环境要求

- Node.js 18+
- npm
- Rust 稳定版工具链，支持 Rust 2021 edition
- 按目标平台安装 Tauri 2 的系统依赖
  - Windows：需要 WebView2 Runtime、MSVC 构建工具及 Tauri Windows 前置依赖
  - 其他平台：参考 Tauri 官方文档安装对应依赖

## 开发

```powershell
npm install
npm run dev
```

`npm run dev` 会先执行 `npm run bundle`，生成前端产物到 `dist/`，再启动 Tauri 开发模式。项目没有配置 Vite dev server 或 HMR，修改前端源码后需要重新构建。

## 构建与打包

```powershell
npm run build
```

`npm run build` 会先执行 `npm run bundle`，再由 Tauri 按当前平台生成原生应用或安装包。产物通常位于 `src-tauri/target/release/bundle/`，该目录已被 `.gitignore` 忽略。

如果只需要构建前端产物：

```powershell
npm run bundle
```

该命令会：

1. 用 esbuild 把 `src/main.jsx` 打包为 `src/bundle.js`
2. 从 `src/styles.css` 生成 `src/bundle.css`
3. 清理 `dist/`，只复制 `index.html`、`bundle.js`、`bundle.css` 到 `dist/`

## 数据与配置

- 用户设置通过 Rust 后端写入 Tauri 应用配置目录中的 `settings.json`
  - Windows 通常位于：`%APPDATA%\com.weiqi.reminder\settings.json`
- 应用不使用 `localStorage` 或云端存储
- “今日完成次数”等统计信息仅在本次运行期间保存，不作为历史记录持久化
- 主窗口尺寸、提醒窗口样式与打包图标在 `src-tauri/tauri.conf.json` 中配置
- Tauri 权限在 `src-tauri/capabilities/default.json` 中配置

## 注意事项

- 当前入口是 `src/main.jsx`；修改 `src/main.js` 不会影响现有构建产物
- `src/bundle.js`、`src/bundle.css`、`dist/`、`src-tauri/target/`、`src-tauri/gen/schemas/` 均为生成物，不建议手工修改
- `package-lock.json` 的根元数据仍为旧名称 `desktop-pet@0.2.2`，与当前 `package.json` 的 `weiqi@0.3.6` 不一致；建议先使用 `npm install`，如要使用 `npm ci` 需先同步锁定文件
- 息屏/亮屏检测仅支持 Windows；开机自启通过 `@tauri-apps/plugin-autostart` 实现
- 当前 Tauri 安全配置中未启用自定义 CSP（`"csp": null`）
