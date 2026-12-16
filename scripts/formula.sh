#!/bin/bash
# Prints the Homebrew formula for a release: formula.sh VERSION FOLDER-WITH-ARCHIVES
set -euo pipefail
version=$1 folder=$2
base=https://github.com/chloe-codes1/oh-my-tuios/releases/download/v$version
entry() {
  local file=omt-$1.tar.gz
  printf '      url "%s"\n      sha256 "%s"\n' "$base/$file" "$(shasum -a 256 "$folder/$file" | cut -d' ' -f1)"
}
for target in {aarch64,x86_64}-{apple-darwin,unknown-linux-gnu}; do
  [ -s "$folder/omt-$target.tar.gz" ] || { echo "omt-$target.tar.gz is missing" >&2; exit 1; }
done
cat <<RUBY
class Omt < Formula
  desc "Ready-made tuios setup for agent-native engineering"
  homepage "https://github.com/chloe-codes1/oh-my-tuios"
  version "$version"
  license "MIT"

  on_macos do
    on_arm do
$(entry aarch64-apple-darwin)
    end
    on_intel do
$(entry x86_64-apple-darwin)
    end
  end

  on_linux do
    on_arm do
$(entry aarch64-unknown-linux-gnu)
    end
    on_intel do
$(entry x86_64-unknown-linux-gnu)
    end
  end

  def install
    bin.install "omt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/omt --version")
  end
end
RUBY
