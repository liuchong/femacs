class Elisp < Formula
  desc "Standalone zero-C-dependency, No-GIL Elisp-compatible CLI and interactive REPL"
  homepage "https://femacs.com/pages/lisp.html"
  version "0.0.2"
  license "GPL-3.0-or-later"

  on_macos do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.2/femacs-v0.0.2-aarch64-apple-darwin.tar.gz"
      sha256 "a0e9978b824b7ec01ca11b0bb38f500ad7e256fa560c9ceac46fb36bda59b0b5"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.2/femacs-v0.0.2-x86_64-apple-darwin.tar.gz"
      sha256 "1b9e2b4b91a47cfde0befaddb857dc7b5c57c2ca8ccaa1a815fc0677564018ec"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.2/femacs-v0.0.2-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "96d775594d9de3adc77083c5384c96b38e6d4d51251d0aa9b91b1b0b8ef89fa5"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.2/femacs-v0.0.2-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "a25d36e97993b33aacdd1ec7e474f58fd969736d7e46ab33e61d9239d5523ae4"
    end
  end

  def install
    bin.install "elisp"
  end

  test do
    assert_match "elisp #{version}", shell_output("#{bin}/elisp --version")
    assert_equal "42", shell_output("#{bin}/elisp --no-auto-warm eval '(+ 20 22)'").strip
  end
end
