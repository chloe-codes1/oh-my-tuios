# oh-my-tuios

**Agent-native 엔지니어링을 위한 [tuios](https://github.com/Gaurav-Gosain/tuios) 설정 모음.** 아무 설정이 없는 Mac에서 시작해, boss agent 하나가 다른 agent들을 움직이고 내가 결과를 볼 때까지 요청을 닫지 않는 터미널까지 만듭니다.

[English](README.md) | 한국어

> 개인이 만든 프로젝트이며 tuios 공식 프로젝트가 아닙니다.

## 빠른 시작

macOS와 git만 있으면 됩니다. `omt setup`은 프로그램을 설치하기 전에 물어봅니다.

```sh
git clone https://github.com/chloe-codes1/oh-my-tuios ~/.oh-my-tuios
cd ~/.oh-my-tuios
./omt setup --dry-run   # 무엇을 할지 먼저 보기
./omt setup
```

없는 프로그램(Homebrew, tuios, 아이콘 폰트, Claude Code, Codex)을 설치하고 설정을 추가한 뒤, 로그인처럼 직접 해야 할 일을 알려줍니다. 중간에 멈추면 다시 실행하면 됩니다.

새 터미널을 열고 실행합니다.

```sh
omt boss            # boss와 요청 보드 열기
tuios attach boss
```

## 들어 있는 것

| 모듈 | 내용 |
| --- | --- |
| `look` | 어두운 테마, 큰 창 옆에 보조 창을 두는 배치, session과 agent가 보이는 sidebar |
| `keys` | `ctrl+a` 기반 tmux 단축키, vim 이동, boss popup ([단축키 표](docs/cheatsheet.md)) |
| `shell` | PATH 설정, Warp에서 tuios를 켤 때 생기는 깜빡임 해결 |
| `agents` | Claude Code와 Codex 연동, `capture`, `handoff`, `tuios-doctor` skill |
| `boss` | 요청 장부, 위임, 실시간 보드, 아침 요약, `spin`, `here`, `done`, `adopt` skill |

원하는 것만 고를 수도 있습니다: `./omt install look keys`

## 기존 설정을 지킵니다

- tuios 설정은 `config.d`에 넣고, 내 `config.toml`이 항상 우선합니다.
- `~/.zshrc`, `CLAUDE.md`, `AGENTS.md`에는 표시된 구역 하나만 추가합니다. 이미 있는 skill은 그대로 둡니다.
- `omt uninstall`로 되돌립니다.

문제가 있으면 `omt doctor`를 실행하세요. 자세한 문서는 영어로 되어 있습니다: [튜토리얼](docs/tutorial.md), [작업 흐름](docs/workflow.md), [설정](docs/configuration.md), [문제 해결](docs/troubleshooting.md)
