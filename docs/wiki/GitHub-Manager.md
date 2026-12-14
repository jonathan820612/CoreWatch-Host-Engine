# 🐙 GitHub Manager

<!-- SCREENSHOT: github-manager.png -->
*![GitHub Manager Screenshot Placeholder](assets/github-manager.png)*

Menu location: **`💻 Dev & Work`** → **`🐙 GitHub Manager`**.

---

## Functions & Features
- **Local Workspace Repository Scanner**: Scans your configured projects directory (**Settings → Directories → Projects Root**) and detects Git working trees.
- **Live Repo Status**: Shows active branch, ahead/behind commit counts, dirty/staged file count, and last commit summary.
- **Quick Developer Actions**:
  - **Open in VS Code** / configured editor
  - **Open Terminal** at repository root
  - **`git fetch` / `git pull`** directly from the card
- **Clone & Releases**:
  - Clone any repository URL or signed-in GitHub repository into your workspace root.
  - Browse repository GitHub Releases, tags, and release assets (uses Windows DPAPI-encrypted GitHub token when signed in or `gh` CLI).
