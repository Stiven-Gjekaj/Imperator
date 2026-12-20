cask "imperator" do
  version "@VERSION@"
  sha256 "@MACOS@"

  url "https://github.com/Stiven-Gjekaj/Imperator/releases/download/v#{version}/Imperator-#{version}-macos-aarch64.dmg"
  name "Imperator"
  desc "Chess against opponents that play as people do"
  homepage "https://github.com/Stiven-Gjekaj/Imperator"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64

  app "Imperator.app"

  zap trash: "~/Library/Application Support/Imperator"
end
