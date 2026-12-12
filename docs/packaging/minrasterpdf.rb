cask "minrasterpdf" do
  version "0.4.0"
  sha256 "0f08310bca5d9493b151d8c475cce1b9aa0584a1246b69d51b202cde2e564417"

  url "https://github.com/cikorsky/minRasterPDF/releases/download/v#{version}/minRasterPDF_#{version}_macos_aarch64.dmg"
  name "minRasterPDF"
  desc "Cross-platform Pure Rust PDF rasterization and anti-copy compression workbench"
  homepage "https://github.com/cikorsky/minRasterPDF"

  depends_on arch: :arm64

  app "minRasterPDF.app"

  zap trash: [
    "~/Library/Application Support/io.github.cikorsky.minrasterpdf",
    "~/Library/Preferences/io.github.cikorsky.minrasterpdf.plist",
  ]
end
