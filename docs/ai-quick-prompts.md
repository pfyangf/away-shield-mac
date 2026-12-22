# Away Shield Mac：AI 编程工具快速接入 Prompt

这份文档给每种 AI 编程工具准备了一段可以直接复制的接入 prompt。把对应工具那一段粘贴给该工具，它会自己配置 hooks，并在运行时把任务状态写到本地文件，锁屏上的 AI 任务状态卡就能显示。

- 这些 prompt 是供复制粘贴的草稿，内容已对照 [ai-status-contract.md](./ai-status-contract.md) 核对。
- Away Shield 目前没有自带上报脚本。prompt 会让 AI 工具自己在 `~/.away-shield/hooks/` 下写一个小脚本，或者直接写状态文件。
- 每个工具写自己的文件 `~/.away-shield/agents/<tool>.json`，不写共享快照 `~/.away-shield/ai-status.json`。同一工具同时出现在两处时，快照优先。
- 状态只有 `waiting`、`running`、`done` 三种。每次写入都是该工具当前的完整任务列表，先写临时文件再重命名。
- 每一段 prompt 都是完整的，可以单独复制。

## 1. Claude Code

```text
请把 Claude Code 接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。请你自己完成下面的配置，不要让我手动改文件。

一、目标
- 在任务开始、等待审批、进行中、完成或会话结束时，把 Claude Code 当前的任务状态写到本地文件：
  ~/.away-shield/agents/claude.json
- Away Shield 只读取 ~/.away-shield/ 下的本地文件，不开放端口。不要启动任何服务，不要监听任何端口。
- Away Shield 没有自带上报脚本。请不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，请你自己在 ~/.away-shield/hooks/ 下写一个很小的本地脚本（这个目录由你创建），例如 ~/.away-shield/hooks/away-shield-claude.sh，由 hook 调用它；也可以让 hook 直接写状态文件。

二、修改配置前
1. 先备份现有配置：如果 ~/.claude/settings.json 存在，复制一份为同目录下带时间戳的备份，例如 ~/.claude/settings.json.away-shield-bak-<时间戳>。如果文件不存在，记录“原来没有这个文件”，并新建一个合法的空配置。
2. 先阅读该文件现有内容。保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如脚本路径 ~/.away-shield/hooks/away-shield-claude.sh）。
4. 保持幂等：如果配置里已经有 command 包含 away-shield-claude 的条目，不要重复添加；如需调整，只改 Away Shield 自己的条目。
5. 不要改写整个文件，用合并的方式编辑，保证结果仍是合法 JSON。

三、配置位置和事件
- 配置文件：~/.claude/settings.json
- 在 settings.json 的 "hooks" 对象里，为这些事件追加 command 类型的 hook：SessionStart、UserPromptSubmit、PreToolUse、PermissionRequest、Notification、Stop、SessionEnd。具体结构以你本机 Claude Code 版本的 hooks 文档和现有配置为准。
- 事件到状态的映射：
  - 任务开始（用户提交任务）：running
  - 等待审批：waiting。PermissionRequest 表示在等待审批，写 waiting。Notification 只有在明确表示需要用户处理（例如等待权限确认）时才写 waiting，否则不改变状态。
  - 进行中（工具调用等活动）：running
  - 一轮完成或会话结束：done

四、状态文件格式
每次写入都写出 Claude Code 当前的完整任务列表（整体替换，没有增量更新接口）。格式如下：

{
  "tool": "claude",
  "name": "Claude Code",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

规则：
- "tool" 固定为 "claude"。
- "state" 只能是 waiting、running、done 这三个值之一。
- "title" 必填且不能为空。用一句话概括当前任务（不超过约 30 个字），不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前的 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被 Away Shield 丢弃。
- 同一工具有多个会话时，每个会话对应一条任务。脚本可以用 ~/.away-shield/hooks/ 下自己的内部记录按会话合并，再写出完整列表；这个内部记录不是 Away Shield 读取的文件。
- 原子写入：先写同一目录下的临时文件（例如 ~/.away-shield/agents/.claude.json.tmp.<pid>），再用 mv 重命名为 ~/.away-shield/agents/claude.json。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 只写 ~/.away-shield/agents/claude.json。不要写 ~/.away-shield/ai-status.json：那个文件是共享快照，同一工具在快照里出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具的状态。如果发现快照里已经有 "claude" 的分组，告诉我，不要擅自修改快照。

五、隐私
- 不要把用户的 prompt 原文、代码、命令内容、文件内容或完整日志写进状态文件或内部记录。
- 只写工具名、简短任务标题和状态（label 只用简短状态词）。

六、不能影响正常使用
- hook 不能阻塞或打断 Claude Code：即使写状态失败，也要正常退出（exit 0），不要输出会改变工具行为的内容。
- 不要打开端口，不要启动服务。

七、安装后检查
1. 运行一次你写的脚本（或直接写入）一条测试记录，例如 title 为 "Away Shield 接入测试"、state 为 "running"。
2. 显示 ~/.away-shield/agents/claude.json 的内容，并用 JSON 解析确认格式正确。
3. 清除测试记录：删除 ~/.away-shield/agents/claude.json（约定中清除单个工具状态的方式就是删除它的文件）。如果文件里已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我：已配置完成，请新开一个 Claude Code 会话，hooks 才会加载。列出你改了哪个文件、备份在哪里、脚本在哪里。

八、卸载方法（当我要求卸载时）
1. 只删除 Away Shield 自己的 hook 条目（command 包含 away-shield 的条目），保留其他所有 hooks 和设置；或者在确认备份之后没有别的改动时，恢复修改前做的备份。
2. 删除你创建的本地脚本和内部记录（~/.away-shield/hooks/ 下属于 claude 的文件）。
3. 删除 ~/.away-shield/agents/claude.json。
4. 不要删除其他工具或其他人的 hooks。
```

## 2. Codex

```text
请把 Codex 接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。请你自己完成下面的配置，不要让我手动改文件。

一、目标
- 在任务开始、等待审批、进行中、完成或会话结束时，把 Codex 当前的任务状态写到本地文件：
  ~/.away-shield/agents/codex.json
- Away Shield 只读取 ~/.away-shield/ 下的本地文件，不开放端口。不要启动任何服务，不要监听任何端口。
- Away Shield 没有自带上报脚本。请不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，请你自己在 ~/.away-shield/hooks/ 下写一个很小的本地脚本（这个目录由你创建），例如 ~/.away-shield/hooks/away-shield-codex.sh，由 hook 调用它；也可以让 hook 直接写状态文件。

二、修改配置前
1. 先备份现有配置：如果 ~/.codex/hooks.json 存在，复制一份为同目录下带时间戳的备份，例如 ~/.codex/hooks.json.away-shield-bak-<时间戳>。如果文件不存在，记录“原来没有这个文件”，并新建一个合法的空配置。
2. 先阅读该文件现有内容。保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如脚本路径 ~/.away-shield/hooks/away-shield-codex.sh）。
4. 保持幂等：如果配置里已经有 command 包含 away-shield-codex 的条目，不要重复添加；如需调整，只改 Away Shield 自己的条目。
5. 不要改写整个文件，用合并的方式编辑，保证结果仍是合法 JSON。

三、配置位置和事件
- 配置文件：~/.codex/hooks.json
- 在 hooks.json 里为这些事件追加 command 类型的 hook：SessionStart、UserPromptSubmit、PreToolUse、PermissionRequest、PostToolUse、Stop、Interrupt、SessionEnd。具体结构以你本机 Codex 版本的 hooks 文档和现有配置为准。如果用户是在 ~/.codex/config.toml 的 [hooks] 里配置 hooks，就在那里追加，不要同时在两处重复配置，并保留原有内容。
- 事件到状态的映射：
  - 任务开始（用户提交任务）：running
  - 等待审批：waiting。PermissionRequest 表示在等待审批，写 waiting。
  - 进行中（工具调用等活动）：running
  - 一轮完成或会话结束：done

四、状态文件格式
每次写入都写出 Codex 当前的完整任务列表（整体替换，没有增量更新接口）。格式如下：

{
  "tool": "codex",
  "name": "Codex",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

规则：
- "tool" 固定为 "codex"。
- "state" 只能是 waiting、running、done 这三个值之一。
- "title" 必填且不能为空。用一句话概括当前任务（不超过约 30 个字），不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前的 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被 Away Shield 丢弃。
- 同一工具有多个会话时，每个会话对应一条任务。脚本可以用 ~/.away-shield/hooks/ 下自己的内部记录按会话合并，再写出完整列表；这个内部记录不是 Away Shield 读取的文件。
- 原子写入：先写同一目录下的临时文件（例如 ~/.away-shield/agents/.codex.json.tmp.<pid>），再用 mv 重命名为 ~/.away-shield/agents/codex.json。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 只写 ~/.away-shield/agents/codex.json。不要写 ~/.away-shield/ai-status.json：那个文件是共享快照，同一工具在快照里出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具的状态。如果发现快照里已经有 "codex" 的分组，告诉我，不要擅自修改快照。

五、隐私
- 不要把用户的 prompt 原文、代码、命令内容、文件内容或完整日志写进状态文件或内部记录。
- 只写工具名、简短任务标题和状态（label 只用简短状态词）。

六、不能影响正常使用
- hook 不能阻塞或打断 Codex：即使写状态失败，也要正常退出（exit 0），不要输出会改变工具行为的内容。
- 不要打开端口，不要启动服务。

七、安装后检查
1. 运行一次你写的脚本（或直接写入）一条测试记录，例如 title 为 "Away Shield 接入测试"、state 为 "running"。
2. 显示 ~/.away-shield/agents/codex.json 的内容，并用 JSON 解析确认格式正确。
3. 清除测试记录：删除 ~/.away-shield/agents/codex.json（约定中清除单个工具状态的方式就是删除它的文件）。如果文件里已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我：已配置完成，请新开一个 Codex 会话，hooks 才会加载。列出你改了哪个文件、备份在哪里、脚本在哪里。
5. 另外告诉我：请在 Codex 里输入 /hooks，审查并信任新加的 Away Shield hook。Codex 的信任按 hook 的哈希记录，非托管 hook 在被信任前不会运行；以后如果这个 hook 被修改，需要重新信任。

八、卸载方法（当我要求卸载时）
1. 只删除 Away Shield 自己的 hook 条目（command 包含 away-shield 的条目），保留其他所有 hooks 和设置；或者在确认备份之后没有别的改动时，恢复修改前做的备份。
2. 删除你创建的本地脚本和内部记录（~/.away-shield/hooks/ 下属于 codex 的文件）。
3. 删除 ~/.away-shield/agents/codex.json。
4. 不要删除其他工具或其他人的 hooks。
5. 告诉我已经卸载，之后可以在 /hooks 里确认 Away Shield 的 hook 已经不在列表中。
```

## 3. Cursor

```text
请把 Cursor 接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。请你自己完成下面的配置，不要让我手动改文件。

一、目标
- 在任务开始、进行中、完成或会话结束时，把 Cursor 当前的任务状态写到本地文件：
  ~/.away-shield/agents/cursor.json
- Away Shield 只读取 ~/.away-shield/ 下的本地文件，不开放端口。不要启动任何服务，不要监听任何端口。
- Away Shield 没有自带上报脚本。请不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，请你自己在 ~/.away-shield/hooks/ 下写一个很小的本地脚本（这个目录由你创建），例如 ~/.away-shield/hooks/away-shield-cursor.sh，由 hook 调用它；也可以让 hook 直接写状态文件。

二、修改配置前
1. 先备份现有配置：如果 ~/.cursor/hooks.json 存在，复制一份为同目录下带时间戳的备份，例如 ~/.cursor/hooks.json.away-shield-bak-<时间戳>。如果文件不存在，记录“原来没有这个文件”，并新建一个合法的空配置。
2. 先阅读该文件现有内容。保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如脚本路径 ~/.away-shield/hooks/away-shield-cursor.sh）。
4. 保持幂等：如果配置里已经有 command 包含 away-shield-cursor 的条目，不要重复添加；如需调整，只改 Away Shield 自己的条目。
5. 不要改写整个文件，用合并的方式编辑，保证结果仍是合法 JSON。

三、配置位置和事件
- 配置文件：~/.cursor/hooks.json
- 文件顶层要有 "version": 1（已有就保留）。在 "hooks" 对象里为这些事件追加条目：sessionStart、beforeSubmitPrompt、preToolUse、postToolUse、stop、sessionEnd。用户级 hooks 从 ~/.cursor/ 目录运行，所以 command 请写绝对路径（例如 /Users/<用户名>/.away-shield/hooks/away-shield-cursor.sh，用实际的 home 路径）。
- 事件到状态的映射：
  - 任务开始（用户提交任务）：running
  - 等待审批：waiting。Cursor 的 hooks 文档里没有已确认的“等待审批”事件，不要编造 PermissionRequest 之类的事件。所以 Cursor 默认只区分 running 和 done；只有在你能从当前版本文档确认某个事件确实表示等待用户操作时，才把它映射为 waiting，并告诉我依据。
  - 进行中（工具调用等活动）：running
  - 一轮完成或会话结束：done

四、状态文件格式
每次写入都写出 Cursor 当前的完整任务列表（整体替换，没有增量更新接口）。格式如下：

{
  "tool": "cursor",
  "name": "Cursor",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

规则：
- "tool" 固定为 "cursor"。
- "state" 只能是 waiting、running、done 这三个值之一。
- "title" 必填且不能为空。用一句话概括当前任务（不超过约 30 个字），不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前的 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被 Away Shield 丢弃。
- 同一工具有多个会话时，每个会话对应一条任务。脚本可以用 ~/.away-shield/hooks/ 下自己的内部记录按会话合并，再写出完整列表；这个内部记录不是 Away Shield 读取的文件。
- 原子写入：先写同一目录下的临时文件（例如 ~/.away-shield/agents/.cursor.json.tmp.<pid>），再用 mv 重命名为 ~/.away-shield/agents/cursor.json。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 只写 ~/.away-shield/agents/cursor.json。不要写 ~/.away-shield/ai-status.json：那个文件是共享快照，同一工具在快照里出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具的状态。如果发现快照里已经有 "cursor" 的分组，告诉我，不要擅自修改快照。

五、隐私
- 不要把用户的 prompt 原文、代码、命令内容、文件内容或完整日志写进状态文件或内部记录。
- 只写工具名、简短任务标题和状态（label 只用简短状态词）。

六、不能影响正常使用
- hook 不能阻塞或打断 Cursor：即使写状态失败，也要正常退出（exit 0），不要输出会改变工具行为的内容。
- 不要打开端口，不要启动服务。
- Cursor 的 preToolUse 属于权限类 hook：hook 以 0 退出但输出不是合法 JSON 时，会阻止这次工具调用；退出码 2 也会阻止操作。所以脚本在处理完状态后，stdout 只输出 {}，并且始终以 0 退出，绝不返回 deny 或退出码 2。

七、安装后检查
1. 运行一次你写的脚本（或直接写入）一条测试记录，例如 title 为 "Away Shield 接入测试"、state 为 "running"。
2. 显示 ~/.away-shield/agents/cursor.json 的内容，并用 JSON 解析确认格式正确。
3. 清除测试记录：删除 ~/.away-shield/agents/cursor.json（约定中清除单个工具状态的方式就是删除它的文件）。如果文件里已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我：已配置完成，请新开一个 Cursor 会话，hooks 才会加载。列出你改了哪个文件、备份在哪里、脚本在哪里。

八、卸载方法（当我要求卸载时）
1. 只删除 Away Shield 自己的 hook 条目（command 包含 away-shield 的条目），保留其他所有 hooks 和设置；或者在确认备份之后没有别的改动时，恢复修改前做的备份。
2. 删除你创建的本地脚本和内部记录（~/.away-shield/hooks/ 下属于 cursor 的文件）。
3. 删除 ~/.away-shield/agents/cursor.json。
4. 不要删除其他工具或其他人的 hooks。
```

## 4. Orca

```text
我在 Orca 里运行。请把当前这个 Orca 会话里实际运行的 AI 编程工具接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。请你自己完成配置，不要让我手动改文件。

一、先确认你是谁
- Orca 是多个 AI 编程工具的宿主。据调研，没有看到 Orca 对外提供给第三方应用订阅状态的公开接口。所以不要去找或配置一个“Orca 专用的 hooks 文件”，也不要假设 Orca 有第三方状态接口。
- 请判断当前在 Orca 里运行的是哪个工具：Claude Code、Codex、Qoder 还是 Cursor。可以根据你自己的身份、环境变量、进程或配置目录（~/.claude、~/.codex、~/.qoder、~/.cursor）来判断。
- 对应关系：Claude Code → tool "claude"，状态文件 ~/.away-shield/agents/claude.json；Codex → "codex"，agents/codex.json；Qoder → "qoder"，agents/qoder.json；Cursor → "cursor"，agents/cursor.json。
- 如果无法确定当前是哪个工具，停下来问我，不要猜，也不要写接入记录。
- 下面按判断出的工具，使用它自己的配置和它自己的状态文件。

二、各工具的配置位置和事件
- Claude Code：~/.claude/settings.json 的 "hooks"。事件：SessionStart、UserPromptSubmit、PreToolUse、PermissionRequest、Notification、Stop、SessionEnd。
- Codex：~/.codex/hooks.json。事件：SessionStart、UserPromptSubmit、PreToolUse、PermissionRequest、PostToolUse、Stop、Interrupt、SessionEnd。
- Qoder：~/.qoder/settings.json 的 "hooks"。事件：SessionStart、UserPromptSubmit、PermissionRequest、Stop、Notification、SessionEnd。
- Cursor：~/.cursor/hooks.json，顶层要有 "version": 1。事件：sessionStart、beforeSubmitPrompt、preToolUse、postToolUse、stop、sessionEnd。用户级 hooks 从 ~/.cursor/ 运行，command 用绝对路径。Cursor 没有已确认的“等待审批”事件，不要编造，默认只区分 running 和 done。Cursor 的 preToolUse 是权限类 hook，输出不是合法 JSON 会阻止工具调用，所以脚本 stdout 只输出 {}，始终以 0 退出。
- 具体结构以该工具本机版本文档和现有配置为准。
- Orca 文档说，已有的 hooks 在 Orca 启动 agent 时会照常运行，所以给这些工具配置的 hooks 在 Orca 里启动它们时也应继续生效。这一点没有在 Orca 里实际运行验证过，配置后请实际跑一个任务确认。

三、修改配置前
1. 先备份该工具现有的配置文件，复制为同目录下带时间戳的备份，例如 <配置文件>.away-shield-bak-<时间戳>。文件不存在时记录下来，并新建合法的空配置。
2. 保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如 ~/.away-shield/hooks/away-shield-<tool>.sh）。
4. 保持幂等：已经有 command 包含 away-shield-<tool> 的条目时不要重复添加。如果这个工具之前已经在 Orca 之外接入过，就直接复用，不要重复配置。
5. 用合并方式编辑，保证结果仍是合法 JSON。

四、状态文件和写入规则
- Away Shield 没有自带上报脚本。不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，在 ~/.away-shield/hooks/ 下自己写一个小脚本（目录由你创建），由 hook 调用；也可以直接写状态文件。
- 每次写入都写出该工具当前的完整任务列表（整体替换，没有增量更新接口）。以 Claude Code 为例：

{
  "tool": "claude",
  "name": "Claude Code",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

- 事件映射：任务开始 → running；等待审批（PermissionRequest，以及明确表示需要用户处理的 Notification）→ waiting；进行中 → running；一轮完成或会话结束 → done。
- "state" 只能是 waiting、running、done。
- "title" 必填且不能为空，用一句话概括当前任务，不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被丢弃。
- 同一工具有多个会话时，每个会话对应一条任务，可用 ~/.away-shield/hooks/ 下自己的内部记录合并后再写出完整列表。
- 原子写入：先写同一目录下的临时文件，再 mv 重命名为目标文件。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 实际任务状态只写该工具自己的 agents/<tool>.json。不要写 ~/.away-shield/ai-status.json：那是共享快照，同一工具在快照中出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具。如果发现快照里已有该工具的分组，告诉我，不要擅自修改。
- 另外写一个 Orca 的接入记录 ~/.away-shield/agents/orca.json，内容固定为：

{
  "tool": "orca",
  "name": "Orca",
  "updated_at": <当前 unix 秒>,
  "tasks": []
}

  这样做是为了让设置里的「已接入的工具」显示 Orca。tasks 为空时，锁屏不会多出一张 Orca 任务卡，因为没有有效任务的分组不会显示。
  - 这个文件只表示 Orca 已接入。不要把 Orca 里运行的任务写进 orca.json，任务状态仍然只写里面那个工具自己的文件。
  - 接入记录也要原子写入：先写同一目录下不以 .json 结尾的临时文件，再 mv 重命名为 orca.json。
  - 保持幂等：orca.json 已存在且 tasks 为空时，可以只更新 updated_at。如果已有的 orca.json 里有任务，把它改成上面的空 tasks 记录，并告诉我原来里面有任务。
  - 不要在 hooks 里反复重写 orca.json，配置时写一次即可。

五、隐私和安全
- 不要把用户的 prompt 原文、代码、命令内容或完整日志写进状态文件。只写工具名、简短任务标题和状态。
- hook 不能阻塞或打断工具：即使写状态失败，也要正常退出（exit 0）。
- Away Shield 只读本地文件，不开放端口。不要启动服务，不要监听端口。

六、安装后检查
1. 运行一次脚本（或直接写入）一条测试记录，例如 title "Away Shield 接入测试"、state "running"。
2. 显示该工具状态文件的内容，并确认是合法 JSON。再显示 ~/.away-shield/agents/orca.json，确认它是合法 JSON，且 tasks 为空。
3. 清除测试记录：删除该工具的 agents/<tool>.json；如果里面已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我当前识别出的工具、改了哪个配置文件、备份和脚本的位置，并提醒我：请在 Orca 里新开一个该工具的会话，hooks 才会加载。
5. 如果当前工具是 Codex，另外提醒我：在 Codex 里输入 /hooks，审查并信任新加的 Away Shield hook。信任按 hook 的哈希记录，hook 被修改后需要重新信任。

七、卸载方法（当我要求卸载时）
1. 只删除该工具配置里 Away Shield 自己的 hook 条目（command 包含 away-shield 的条目），保留其他 hooks 和设置；或者在确认备份之后没有别的改动时恢复备份。
2. 删除你为该工具创建的本地脚本和内部记录。
3. 删除该工具的 ~/.away-shield/agents/<tool>.json。
4. 删除 Orca 的接入记录 ~/.away-shield/agents/orca.json。
5. 不要删除其他 hooks，也不要改动 Orca 自己管理的设置。
```

## 5. Qoder

```text
请把 Qoder 接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。请你自己完成下面的配置，不要让我手动改文件。

一、目标
- 在任务开始、等待审批、进行中、完成或会话结束时，把 Qoder 当前的任务状态写到本地文件：
  ~/.away-shield/agents/qoder.json
- Away Shield 只读取 ~/.away-shield/ 下的本地文件，不开放端口。不要启动任何服务，不要监听任何端口。
- Away Shield 没有自带上报脚本。请不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，请你自己在 ~/.away-shield/hooks/ 下写一个很小的本地脚本（这个目录由你创建），例如 ~/.away-shield/hooks/away-shield-qoder.sh，由 hook 调用它；也可以让 hook 直接写状态文件。

二、修改配置前
1. 先备份现有配置：如果 ~/.qoder/settings.json 存在，复制一份为同目录下带时间戳的备份，例如 ~/.qoder/settings.json.away-shield-bak-<时间戳>。如果文件不存在，记录“原来没有这个文件”，并新建一个合法的空配置。
2. 先阅读该文件现有内容。保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如脚本路径 ~/.away-shield/hooks/away-shield-qoder.sh）。
4. 保持幂等：如果配置里已经有 command 包含 away-shield-qoder 的条目，不要重复添加；如需调整，只改 Away Shield 自己的条目。
5. 不要改写整个文件，用合并的方式编辑，保证结果仍是合法 JSON。

三、配置位置和事件
- 配置文件：~/.qoder/settings.json
- Qoder 的 hooks 配置方式与 Claude Code 类似。在 settings.json 的 "hooks" 对象里，为这些事件追加 command 类型的 hook：SessionStart、UserPromptSubmit、PermissionRequest、Stop、Notification、SessionEnd。具体结构以你本机 Qoder 版本的 hooks 文档和现有配置为准。
- 事件到状态的映射：
  - 任务开始（用户提交任务）：running
  - 等待审批：waiting。PermissionRequest 表示在等待审批，写 waiting。Notification 只有在明确表示需要用户处理时才写 waiting，否则不改变状态。
  - 进行中（工具调用等活动）：running
  - 一轮完成或会话结束：done

四、状态文件格式
每次写入都写出 Qoder 当前的完整任务列表（整体替换，没有增量更新接口）。格式如下：

{
  "tool": "qoder",
  "name": "Qoder",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

规则：
- "tool" 固定为 "qoder"。
- "state" 只能是 waiting、running、done 这三个值之一。
- "title" 必填且不能为空。用一句话概括当前任务（不超过约 30 个字），不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前的 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被 Away Shield 丢弃。
- 同一工具有多个会话时，每个会话对应一条任务。脚本可以用 ~/.away-shield/hooks/ 下自己的内部记录按会话合并，再写出完整列表；这个内部记录不是 Away Shield 读取的文件。
- 原子写入：先写同一目录下的临时文件（例如 ~/.away-shield/agents/.qoder.json.tmp.<pid>），再用 mv 重命名为 ~/.away-shield/agents/qoder.json。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 只写 ~/.away-shield/agents/qoder.json。不要写 ~/.away-shield/ai-status.json：那个文件是共享快照，同一工具在快照里出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具的状态。如果发现快照里已经有 "qoder" 的分组，告诉我，不要擅自修改快照。

五、隐私
- 不要把用户的 prompt 原文、代码、命令内容、文件内容或完整日志写进状态文件或内部记录。
- 只写工具名、简短任务标题和状态（label 只用简短状态词）。

六、不能影响正常使用
- hook 不能阻塞或打断 Qoder：即使写状态失败，也要正常退出（exit 0），不要输出会改变工具行为的内容。
- 不要打开端口，不要启动服务。

七、安装后检查
1. 运行一次你写的脚本（或直接写入）一条测试记录，例如 title 为 "Away Shield 接入测试"、state 为 "running"。
2. 显示 ~/.away-shield/agents/qoder.json 的内容，并用 JSON 解析确认格式正确。
3. 清除测试记录：删除 ~/.away-shield/agents/qoder.json（约定中清除单个工具状态的方式就是删除它的文件）。如果文件里已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我：已配置完成，请新开一个 Qoder 会话，hooks 才会加载。列出你改了哪个文件、备份在哪里、脚本在哪里。

八、卸载方法（当我要求卸载时）
1. 只删除 Away Shield 自己的 hook 条目（command 包含 away-shield 的条目），保留其他所有 hooks 和设置；或者在确认备份之后没有别的改动时，恢复修改前做的备份。
2. 删除你创建的本地脚本和内部记录（~/.away-shield/hooks/ 下属于 qoder 的文件）。
3. 删除 ~/.away-shield/agents/qoder.json。
4. 不要删除其他工具或其他人的 hooks。
```

## 核对说明与不确定之处

- 已核对：状态文件路径、`tool` 取值、三种 `state`、整体替换、原子写入、`updated_at` 超过 2 小时丢弃、没有有效任务的分组会被丢弃、快照优先于 `agents/<tool>.json`、不开端口。依据是 `docs/ai-status-contract.md` 和 `src-tauri/src/ai_status.rs`。
- 约定里清除单个工具状态的方式是删除 `agents/<tool>.json`。写入空任务列表也会让该分组被丢弃，但 prompt 统一用删除文件。
- Claude Code、Codex、Qoder 的事件名和配置位置来自调研报告对官方文档的摘录，本地没有保存这三家的 hooks 原文，所以 prompt 让工具以本机版本的文档为准。
- Cursor 的事件名和配置格式来自本地保存的 Cursor hooks 文档。该页面的标题显示为 “Agents Window hooks / Grok Build”，Cursor 的品牌或文档结构可能有变化，以用户实际版本为准。
- Orca 里运行的工具会沿用各自的 hooks，这一点依据 Orca 文档的描述，没有实际运行 Orca 验证。
- 这些 prompt 本身没有在任何 AI 工具里实际执行过。

## 通用

```text
请把你自己（当前这个 AI 编程工具）接入 Away Shield Mac（锁屏上的 AI 任务状态卡）。这段说明适用于没有单独列出接入说明的工具。请你自己完成下面的配置，不要让我手动改文件。

一、先确认你是谁
1. 判断你自己是哪个 AI 编程工具，依据你自己的身份、环境变量、进程和配置目录。
2. 如果你是 Orca 这类宿主（本身运行其他 AI 编程工具），不要给宿主本身配置任务 hooks。请判断里面实际运行的是哪个工具，配置那个工具自己的 hooks，实际任务状态写那个工具自己的文件，状态文件里写那个工具的 tool id 和名称。
   - 如果宿主是 Orca，另外写一个接入记录 ~/.away-shield/agents/orca.json，内容固定为 {"tool":"orca","name":"Orca","updated_at":<当前 unix 秒>,"tasks":[]}。这样做是为了让设置里的「已接入的工具」显示 Orca。tasks 为空时，锁屏不会多出一张 Orca 任务卡，因为没有有效任务的分组不会显示。不要把任务写进 orca.json。写入时先写同一目录下不以 .json 结尾的临时文件，再 mv 重命名。如果已有的 orca.json 里有任务，把它改成这个空 tasks 记录，并告诉我原来里面有任务。
   - 如果宿主不是 Orca，不要写 orca.json，也不要自己给这个宿主另建接入记录，停下来问我。
   - 如果无法确定里面实际运行的是哪个工具，停下来问我，也不要写接入记录。
3. 如果你（或宿主里实际运行的工具）其实是 Claude Code、Codex、Cursor 或 Qoder，就沿用它已有的约定：tool 分别为 "claude"、"codex"、"cursor"、"qoder"，文件分别为 ~/.away-shield/agents/claude.json、codex.json、cursor.json、qoder.json，不要另起一个 id。
4. 如果无法确定你是哪个工具，或者无法确定该改哪个配置文件，停下来问我，不要猜。

二、选择 tool id 和名称
- 为自己选一个简短的 tool id：只用小写英文字母、数字和连字符，以字母开头，例如工具常用的英文短名。不要用空格、斜杠、点或其他符号。
- 不要选用 claude、codex、cursor、qoder、orca，也不要选用会被识别成它们的写法（claude-code、claude_code、claudecode、openai-codex、openai_codex、cursor-agent、cursor_agent），除非你就是那个工具。
- 先看 ~/.away-shield/agents/ 下已有的文件。如果 <tool id>.json 已存在，并且里面的 "name" 不是你自己，说明这个 id 已被别的工具占用：换一个 id，或者停下来问我，不要覆盖别的工具的文件。
- "name" 写你自己对外使用的名称（宿主里实际运行的工具就写那个工具的名称）。锁屏上显示的是 "name"。
- 选定后保持不变：以后每次写入都用同一个 tool id 和同一个文件。下文用 <tool> 表示你选定的 tool id。

三、目标
- 在任务开始、等待审批、进行中、完成或会话结束时，把你当前的任务状态写到本地文件：
  ~/.away-shield/agents/<tool>.json
- Away Shield 只读取 ~/.away-shield/ 下的本地文件，不开放端口。不要启动任何服务，不要监听任何端口。
- Away Shield 没有自带上报脚本。请不要在 Away Shield 仓库里找脚本，也不要下载脚本。需要的话，请你自己在 ~/.away-shield/hooks/ 下写一个很小的本地脚本（这个目录由你创建），例如 ~/.away-shield/hooks/away-shield-<tool>.sh，由 hook 调用它；也可以让 hook 直接写状态文件。

四、找到配置位置
- 找到你自己的用户级 hooks 配置（或作用相同的、能在任务开始、工具调用、等待用户、结束时执行命令的机制）。以你本机版本的官方文档和现有配置为准，不要套用其他工具的路径或事件名。
- 如果找不到这样的机制，或者无法确定该改哪个文件，停下来告诉我你查到了什么，不要猜，不要改一个不确定的文件，也不要为此启动常驻服务或开放端口。

五、修改配置前
1. 先备份现有配置：如果目标配置文件存在，复制一份为同目录下带时间戳的备份，例如 <配置文件>.away-shield-bak-<时间戳>。如果文件不存在，记录“原来没有这个文件”，并新建一个合法的空配置。
2. 先阅读该文件现有内容。保留用户已有的 hooks 和其他所有设置，只追加 Away Shield 自己的 hook 条目。
3. 给 Away Shield 的条目标记：command 里包含 away-shield（例如脚本路径 ~/.away-shield/hooks/away-shield-<tool>.sh）。
4. 保持幂等：如果配置里已经有 command 包含 away-shield-<tool> 的条目，不要重复添加；如需调整，只改 Away Shield 自己的条目。
5. 不要改写整个文件，用合并的方式编辑，保证结果仍是合法的配置格式。

六、事件到状态的映射
- 任务开始（用户提交任务）：running
- 等待审批：waiting。只有在你能从当前版本文档确认某个事件确实表示等待用户审批或处理时，才把它映射为 waiting。没有这样的事件时，不要编造，只区分 running 和 done，并告诉我。
- 进行中（工具调用等活动）：running
- 一轮完成或会话结束：done

七、状态文件格式
每次写入都写出你当前的完整任务列表（整体替换，没有增量更新接口）。格式如下：

{
  "tool": "<tool>",
  "name": "<你自己的名称>",
  "updated_at": 1766325600,
  "tasks": [
    { "title": "简短任务标题", "state": "running", "label": "进行中" }
  ]
}

规则：
- "tool" 固定为你选定的 tool id，并且和文件名 <tool>.json 一致。
- "name" 必填，写你自己的名称。
- "state" 只能是 waiting、running、done 这三个值之一。
- "title" 必填且不能为空。用一句话概括当前任务（不超过约 30 个字），不要原样复制用户的 prompt。
- "label" 可选，只用简短状态词，例如 等待审批、进行中、已完成。
- "updated_at" 每次写入都设为当前的 unix 秒（例如 date +%s）。超过 2 小时没有更新的分组会被 Away Shield 丢弃。
- 同一工具有多个会话时，每个会话对应一条任务。脚本可以用 ~/.away-shield/hooks/ 下自己的内部记录按会话合并，再写出完整列表；这个内部记录不是 Away Shield 读取的文件。
- 原子写入：先写同一目录下的临时文件（例如 ~/.away-shield/agents/.<tool>.json.tmp.<pid>，不要以 .json 结尾），再用 mv 重命名为 ~/.away-shield/agents/<tool>.json。目录不存在时先 mkdir -p ~/.away-shield/agents。
- 只写 ~/.away-shield/agents/<tool>.json。不要写 ~/.away-shield/ai-status.json：那个文件是共享快照，同一工具在快照里出现时会覆盖 agents/ 下的文件，写入它也可能覆盖其他工具的状态。如果发现快照里已经有你这个 tool id 的分组，告诉我，不要擅自修改快照。

八、隐私
- 不要把用户的 prompt 原文、代码、命令内容、文件内容或完整日志写进状态文件或内部记录。
- 只写工具名、简短任务标题和状态（label 只用简短状态词）。

九、不能影响正常使用
- hook 不能阻塞或打断你的正常工作：即使写状态失败，也要正常退出（exit 0），不要输出会改变工具行为的内容。
- 如果某个 hook 会根据你的输出或退出码决定是否允许操作（例如权限类 hook），先查清它的约定，确保 hook 不会阻止、拒绝或改变任何操作。
- 不要打开端口，不要启动服务。

十、安装后检查
1. 运行一次你写的脚本（或直接写入）一条测试记录，例如 title 为 "Away Shield 接入测试"、state 为 "running"。
2. 显示 ~/.away-shield/agents/<tool>.json 的内容，并用 JSON 解析确认格式正确，"tool" 和 "name" 符合上面的规则。
3. 清除测试记录：删除 ~/.away-shield/agents/<tool>.json（约定中清除单个工具状态的方式就是删除它的文件）。如果文件里已有真实任务，只移除测试那一条并重写完整列表。
4. 告诉我：已配置完成，请新开一个会话，hooks 才会加载。列出你识别出的工具、选定的 tool id 和 name、改了哪个文件、备份在哪里、脚本在哪里。
5. 如果你的工具要求用户审查或信任新加的 hook 才会运行，告诉我在哪里确认。

十一、卸载方法（当我要求卸载时）
1. 只删除 Away Shield 自己的 hook 条目（command 包含 away-shield-<tool> 的条目），保留其他所有 hooks 和设置；或者在确认备份之后没有别的改动时，恢复修改前做的备份。
2. 删除你创建的本地脚本和内部记录（~/.away-shield/hooks/ 下属于 <tool> 的文件）。
3. 删除 ~/.away-shield/agents/<tool>.json。
4. 如果接入时写过 Orca 的接入记录 ~/.away-shield/agents/orca.json，也删除它。
5. 不要删除其他工具或其他人的 hooks。
```
