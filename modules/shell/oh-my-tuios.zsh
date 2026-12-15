# oh-my-tuios: shell. Sourced from ~/.zshrc.

if ! command -v brew >/dev/null && [ -x /opt/homebrew/bin/brew ]; then
  eval "$(/opt/homebrew/bin/brew shellenv)"
fi
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *) export PATH="$HOME/.local/bin:$PATH" ;;
esac

# A tuios daemon started from Warp passes Warp's variables to every pane. Agents then
# send Warp notifications and the dock flickers, so start tuios without them.
tuios() {
  local name
  local -a unset_args
  for name in ${(f)"$(env | sed -nE 's/^(WARP_[A-Za-z0-9_]*|TERM_PROGRAM[A-Z_]*)=.*/\1/p')"}; do
    unset_args+=(-u "$name")
  done
  env "${unset_args[@]}" tuios "$@"
}
