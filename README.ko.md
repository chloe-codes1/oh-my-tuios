<p align="center">
  <img src="docs/images/logo.svg" width="240" alt="빨간 넥타이를 매고 윙크하는 초록색 터미널 캐릭터 Omt와 작은 helper 둘">
</p>

<h1 align="center">oh-my-tuios</h1>

**Agent-native 엔지니어링을 위한 [tuios](https://github.com/Gaurav-Gosain/tuios) 설정 모음.** 아무 설정이 없는 Mac에서 시작해, boss agent 하나가 다른 agent들을 움직이고 내가 결과를 볼 때까지 요청을 닫지 않는 터미널까지 만듭니다.

[English](README.md) | 한국어

> 개인이 만든 프로젝트이며 tuios 공식 프로젝트가 아닙니다.

![왼쪽 boss가 결정할 일과 새 결과를 하나씩 알려주고, 오른쪽 보드가 요청 다섯 개를 상태별로 보여주는 화면](docs/images/overview.png)

<sub>boss와 그 옆 창에 띄운 `omt board`. 스크린샷의 내용은 모두 지어낸 예시입니다.</sub>

## 빠른 시작

macOS와 [Homebrew](https://brew.sh)가 필요합니다. `omt setup`은 프로그램을 설치하기 전에 물어봅니다.

```sh
brew install chloe-codes1/tap/omt
omt setup --dry-run   # 무엇을 할지 먼저 보기
omt setup
```

어떤 agent를 쓰는지 묻고, 없는 프로그램(tuios, 아이콘 폰트, 고른 agent)을 설치하고 설정을 추가한 뒤, 로그인처럼 직접 해야 할 일을 알려줍니다. 중간에 멈추면 다시 실행하면 됩니다.

이미 쓰는 agent에게 맡겨도 됩니다. 아래를 붙여 넣으세요.

```
oh-my-tuios를 설정해줘. https://raw.githubusercontent.com/chloe-codes1/oh-my-tuios/main/docs/install-with-an-agent.md 를 따라줘.
```

새 터미널을 열고 실행합니다.

```sh
omt boss            # boss와 요청 보드 열기
```

## 쓰는 agent를 고릅니다

`claude`, `codex`, `opencode`, `cursor`, `copilot`, `pi` 중에서 고르고 섞어 쓸 수 있습니다.

```sh
omt install --agents opencode,codex          # 첫 번째가 boss
omt install --agent-command 'claude --model sonnet'   # 실제 작업을 맡을 agent
omt spin R-001 --agent cursor                # 이 요청만 다른 agent로
```

매일 써 본 것은 Claude Code와 Codex입니다. 나머지는 공식 문서에 맞춰 만들었고 아직 테스트가 더 필요합니다. `plugins`는 Claude Code와 Codex, `guards`는 Claude Code에서만 동작합니다.

## 들어 있는 것

| 모듈 | 내용 |
| --- | --- |
| `look` | 어두운 테마, 큰 창 옆에 보조 창을 두는 배치, session과 agent가 보이는 sidebar |
| `keys` | `ctrl+a` 기반 tmux 단축키, vim 이동, boss popup ([단축키 표](docs/cheatsheet.md)) |
| `shell` | PATH 설정, Warp에서 tuios를 켤 때 생기는 깜빡임 해결 |
| `agents` | 고른 agent와 tuios 연동, `capture`, `handoff`, `review-change`, `tuios-doctor` skill |
| `boss` | 요청 장부, 위임, 실시간 보드, 아침 요약, `spin`, `here`, `done`, `adopt` skill |

원하는 것만 고를 수도 있습니다: `omt install look keys`. 아래 세 모듈은 직접 고를 때만 추가됩니다.

| 모듈 | 내용 |
| --- | --- |
| `plugins` | [pstack](https://github.com/cursor/plugins/tree/main/pstack), [ponytail](https://github.com/DietrichGebert/ponytail), [superpowers](https://github.com/obra/superpowers), Codex review |
| `rules` | agent에게 주는 짧은 작업 규칙 |
| `guards` | Claude Code가 push나 댓글 작성 전에 묻고, Codex는 `--approve-for-me`로만 시작 |

## Software factory

![왼쪽에 단계 네 개를 가진 task boss, 오른쪽에 worker 두 개](docs/images/delegation.png)

코드 변경은 합의, 계획, 구현, 증명, 검토 단계를 거치고, 나는 결정할 때만 나섭니다. [자세히 보기](docs/factory.md)

## 기존 설정을 지킵니다

- tuios 설정은 `config.d`에 넣고, 내 `config.toml`이 항상 우선합니다.
- `~/.zshrc`와 agent 지침 파일(`CLAUDE.md`, `AGENTS.md`)에는 표시된 구역 하나만 추가합니다. 이미 있는 skill은 그대로 둡니다.
- `omt uninstall`로 모두, `omt uninstall keys`로 모듈 하나만 되돌립니다.

문제가 있으면 `omt doctor`를 실행하세요. 자세한 문서는 영어로 되어 있습니다: [튜토리얼](docs/tutorial.md), [작업 흐름](docs/workflow.md), [설정](docs/configuration.md), [문제 해결](docs/troubleshooting.md)
