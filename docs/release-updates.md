# Away Shield Mac：发布带更新签名的版本

应用内更新从
`https://github.com/pfyangf/away-shield-mac/releases/latest/download/latest.json`
读取更新信息，并用 `src-tauri/tauri.conf.json` 里 `plugins.updater.pubkey` 校验更新包签名。

发布流程在 `.github/workflows/macos-release.yml`。普通的
`.github/workflows/macos-build.yml`（push 到 main 或手动触发）保持不变，只上传未签名的构建产物，不会创建 Release。

## 需要配置的 Secret

在仓库 Settings → Secrets and variables → Actions 中配置：

| Secret | 必需 | 说明 |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | 是 | 更新签名私钥的内容（与 `plugins.updater.pubkey` 配对的那把）。 |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 视私钥而定 | 私钥的密码。当前私钥可以用空密码解开，因此可以不配置；未配置时 Tauri CLI 按空密码处理。 |

私钥只放在 Secret 里，不要提交进仓库，也不要写进日志或文档。

注意：应用本身没有 Apple Developer ID 签名，也没有公证。更新签名只用于更新校验，首次打开时 Gatekeeper 仍可能拦截。

## 发布一个新版本

1. 把版本号改高，三处保持一致：`src-tauri/tauri.conf.json` 的 `version`、
   `src-tauri/Cargo.toml` 的 `[package] version`、`package.json` 的 `version`。
   新版本号必须**高于已安装的版本**，否则客户端不会提示更新。
2. 提交并推送到 `main`。
3. 在该提交上创建并推送版本 tag，格式为 `vX.Y.Z`，例如：

   ```sh
   git tag v0.1.1
   git push origin v0.1.1
   ```

   推送 tag 会触发 `macOS signed updater release`。也可以在 Actions 页面手动运行该 workflow，
   填入一个**已经存在**的 tag。
4. workflow 会检查 tag 与三处版本号一致，不一致就失败。当前版本是 0.1.0，所以推 `v0.1.0`
   虽然能通过版本检查，但不会比已安装的 0.1.0 更新；第一个更新版本应使用更高的版本号，例如 0.1.1。
5. 成功后 Release 中应有：
   - `.dmg`（手动安装用）
   - `.app.tar.gz`（更新包）
   - `.app.tar.gz.sig`（更新签名）
   - `latest.json`（包含 `version`、`darwin-aarch64` 和 `darwin-x86_64`，两者指向同一个 universal 更新包）

   产物也会作为 Actions artifact `away-shield-mac-release-<tag>` 保存 30 天。

workflow 先创建草稿 Release，上传文件并生成 `latest.json` 后再发布，避免客户端读到缺少
`latest.json` 的 Release。`latest.json` 里的下载地址取自 GitHub 返回的资源地址，
所以即使文件名中的空格被 GitHub 换成点号，地址也能对上。

如果某个 tag 的 Release 已经发布，重新运行会失败。需要重发时，先删除该 Release（保留 tag），或者发布更高的版本。
