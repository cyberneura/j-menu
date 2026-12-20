# What j-menu can do

j-menu is a menu of the commands you use in a project. Type `j`, press Enter, choose a command, and press Enter
again. This page shows what you can do with it.

![Typing j, searching for "test" and running it, deploying with a tag that is asked for, and starting two dev servers in panes](images/demo.gif)

- [A menu for each project, in a file you can commit](#a-menu-for-each-project-in-a-file-you-can-commit)
- [Group commands in submenus](#group-commands-in-submenus)
- [Type a value when the command runs](#type-a-value-when-the-command-runs)
- [Find an entry by typing](#find-an-entry-by-typing)
- [npm scripts, make targets, Cargo and Gradle without any setup](#npm-scripts-make-targets-cargo-and-gradle-without-any-setup)
- [cd and export change your own shell](#cd-and-export-change-your-own-shell)
- [Start several commands at once, each in a pane](#start-several-commands-at-once-each-in-a-pane)
- [Commands run in the right folder, wherever you type j](#commands-run-in-the-right-folder-wherever-you-type-j)
- [Let an AI agent write the menu](#let-an-ai-agent-write-the-menu)

## A menu for each project, in a file you can commit

![The menu of a project: Run the tests, Deploy, Search the code and more, with the help of the selected entry and its command at the bottom](images/menu.png)

Put a `.j-menu.yaml` (or `.toml`, `.json`) in the project and commit it, and everyone on the project gets the same
menu. The line at the bottom shows the command that Enter will run, and the grey line above it shows the `help` you
wrote for the entry.

```yaml
menu:
  - title: Run the tests
    help: Runs the unit tests and prints the coverage.
    shell: ./scripts/test.sh
  - title: Log in to the staging server
    shell: ssh deploy@staging.example.com
```

The command gets the terminal as if you had typed it, so `ssh`, `vim` and `top` work normally. Personal entries can
go in `.j-menu.local.yaml` next to it, and entries for every folder in `j-menu/config.yaml` in your user configuration
folder (`~/Library/Application Support/j-menu/` on macOS, `$XDG_CONFIG_HOME/j-menu/` or `~/.config/j-menu/` on Linux).
All the files found are put together in one menu.

## Group commands in submenus

![The Deploy submenu with staging and production, under the help text of Deploy](images/submenu.png)

An entry with a `submenu` opens with `l` or `→` and closes with `h` or `←`. Entries that open are marked with `>`.

```yaml
  - title: Deploy
    help: Pick the environment to deploy to. Production asks for a tag.
    submenu:
      - title: staging
        shell: ./scripts/deploy.sh staging
      - title: production
        shell: ./scripts/deploy.sh production {tag}
        args:
          - name: tag
            prompt: Tag to deploy
            default: v2.4.0
```

## Type a value when the command runs

![After choosing production, the bottom line asks "Tag to deploy:" with v2.4.0 already filled in](images/args.png)

`args` asks for values when you run the entry and puts them into the command in place of `{name}`. A `default` is
filled in, so Enter alone uses it.

## Find an entry by typing

![Typing /ser leaves only "Dev servers (web + api)" and "Log in to the staging server"](images/search.png)

Press `/` and type: only the entries whose title has those letters stay. Enter runs the first one, so `/dep` then
Enter is often all it takes.

## Copy a command instead of running it

Press `c` and the command of the selected entry goes to the clipboard. The menu stays open, so you can paste the
command into your shell and change it before you run it. Over SSH it is copied to your own computer's clipboard,
if your terminal allows it (OSC 52).

## npm scripts, make targets, Cargo and Gradle without any setup

![The package.json submenu lists pnpm run build, check, dev, lint and preview](images/auto.png)

With no settings at all, j-menu finds the project files in the folder and the folders above it, and adds their
commands:

- `package.json`: every script, run with pnpm, yarn, bun or npm, depending on the lock file
- `Makefile`: every target that runs without extra values
- `Cargo.toml`: `build`, `test`, `check`, `run`, and `fmt` / `clippy` when installed
- Gradle: `tasks` and the usual tasks of the plugins in the build script

Each one becomes a submenu after your own entries. They can be turned off, all or one by one, with
`auto_launchers`.

## cd and export change your own shell

![Running "Go to the API folder" moves the prompt into api, and the up arrow brings back "cd api" from the history](images/shell-function.png)

With the shell function (`eval "$(j-menu --shell-init zsh)"`, also for bash and fish), the chosen command runs in your
own shell. So an entry like `cd api` or `export AWS_PROFILE=dev` stays in effect afterwards. The command is also added
to your shell history, so the up arrow brings it back to run or edit.

## Start several commands at once, each in a pane

![Two panes, web and api, each showing the output of its dev server](images/panes.png)

Since 0.4.0, the commands under `parallel` start together, and each one gets a pane with the newest lines of its
output. A pane title turns green or red when its command ends. Ctrl-C stops them all, including what they started.
Use `parallel-merged` instead to let them all write to the terminal directly.

```yaml
  - title: Dev servers (web + api)
    parallel:
      - title: web
        shell: ./scripts/dev-web.sh
      - title: api
        shell: ./scripts/dev-api.sh
```

## Commands run in the right folder, wherever you type j

An entry runs in the folder of the file that defines it, not where you typed `j`. A `.j-menu.yaml` at the top of a
repository can say `shell: pytest`, and the entry works from any folder inside it. `run_in_current_directory: true`
runs an entry where you are instead. `merge: false` makes a file a fallback that is used only when no closer file
exists. `j-menu --show-config` lists the files that were read.

## Let an AI agent write the menu

The repository has an agent skill that explains the settings file, so Claude Code, Codex, Cursor and other agents can
add and edit menu entries for you:

```shell
npx skills add cyberneura/j-menu
```
