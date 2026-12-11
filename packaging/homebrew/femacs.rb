class Femacs < Formula
  desc "Command-line launchers (femacs, fe) for the Fe editor on macOS"
  homepage "https://femacs.com/"
  version "0.0.3"
  license "GPL-3.0-or-later"

  on_macos do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-aarch64-apple-darwin.tar.gz"
      sha256 "94212f1722f534953580b28195d6519d5cc1209e329417b553c361e4d6d90b22"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-x86_64-apple-darwin.tar.gz"
      sha256 "776bf93e350094c8929e2501a6fdbad11ecf5fd4abbca1899eef3d02fc35a037"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "49a292a0a73c1fc1bf87216e7f6b13b5cc378c1ff5934bdf1a25b2ca0ae484a5"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "7a2d85dacf23a87c1701fc82c893c793494cab442510a66f2bb6c1bda52b7324"
    end
  end

  def install
    bin.install "femacs", "fe"
  end

  test do
    assert_predicate bin/"femacs", :executable?
    assert_predicate bin/"fe", :executable?
    output = IO.popen([bin/"fe", "--help"], err: [:child, :out], &:read)
    assert_match(/Usage: fe|requires macOS|Fe\.app|Femacs\.app/, output)
  end
end
