class Femacs < Formula
  desc "Command-line launchers (femacs, fe) for the Fe editor on macOS"
  homepage "https://femacs.com/"
  version "0.0.3"
  license "GPL-3.0-or-later"

  on_macos do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-aarch64-apple-darwin.tar.gz"
      sha256 "0ee14b32807e6aa2d42a0f70551f2e51c1dfc829e52240fa168c9d3210b1cf94"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-x86_64-apple-darwin.tar.gz"
      sha256 "2195c325bb79a33edb20102a9d6e5518f4d02f4c03691e83f83ba32f22599df0"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "8d0581e0f9daad988ae31d8076371000058cca65b244ab99cb1aee4485ac0444"
    end

    on_intel do
      url "https://github.com/liuchong/femacs/releases/download/v0.0.3/femacs-v0.0.3-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "0a6867380eb998e35bc8c34ae72b7405c54ae74fbec600f4e780ed86492e2bce"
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
