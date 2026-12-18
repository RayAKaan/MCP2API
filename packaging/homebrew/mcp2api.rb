class Mcp2api < Formula
  desc "Local MCP tool gateway with verified result projections"
  homepage "https://github.com/RayAKaan/MCP2API"
  version "0.5.0"
  # Update url/sha256 per verified release artifact before publishing.
  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/RayAKaan/MCP2API/releases/download/v0.5.0/mcp2api-0.5.0-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_VERIFIED_SHA256"
    else
      url "https://github.com/RayAKaan/MCP2API/releases/download/v0.5.0/mcp2api-0.5.0-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_VERIFIED_SHA256"
    end
  end
  on_linux do
    url "https://github.com/RayAKaan/MCP2API/releases/download/v0.5.0/mcp2api-0.5.0-x86_64-unknown-linux-gnu.tar.gz"
    sha256 "REPLACE_WITH_VERIFIED_SHA256"
  end

  def install
    bin.install "mcp2api"
  end

  test do
    assert_match "mcp2api", shell_output("#{bin}/mcp2api --version")
  end
end
