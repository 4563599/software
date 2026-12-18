#!/usr/bin/env bash
# 列出仓库里被公司加密软件加密的文件（文件开头是 %TSD-Header），只列路径，不读内容。
# Claude Code：evchargo 的 SessionStart hook 自动运行。Codex：开始在 evchargo 工作时手动运行。
# 用法：bash list-encrypted.sh [仓库目录]；不传时用 CLAUDE_PROJECT_DIR，再没有就用当前目录。
repo="${1:-${CLAUDE_PROJECT_DIR:-$PWD}}"
cd "$repo" 2>/dev/null || exit 0
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || exit 0

files=$({ git ls-files -z; git ls-files -z --others --exclude-standard; } |
  xargs -0 grep -l -a -m1 '^%TSD-Header' 2>/dev/null)
name=$(basename "$(git rev-parse --show-toplevel)")

if [ -z "$files" ]; then
  echo "加密文件扫描：$name 没有加密文件。"
  exit 0
fi

count=$(printf '%s\n' "$files" | wc -l | tr -d ' ')
echo "加密文件扫描：$name 有 $count 个文件被公司加密软件加密，普通读取和搜索看不到内容。"
echo "按 kotlin 技能第 14 条处理：搜索用 git grep；读取用 git show :路径，有未提交改动时用 git diff --no-index -- /dev/null 路径；修改用补丁 + git apply。"
printf '%s\n' "$files"
