import Foundation

/// The public index contains only suite-compatible releases. Older standalone
/// editor downloads are never offered as Hub updates. It cannot supply a URL,
/// a command, or an installer to run.
struct PublishedApps: Decodable {
  struct Release: Decodable {
    let product: Product
    let version, build, minimumMacOS, architecture, tag: String

    var page: URL {
      let repo: String
      switch product {
      case .hub: repo = "NeuralCreativeSuite"
      case .chroma: repo = "NeuralChroma"
      case .vektor: repo = "Neural-Vektor"
      case .audacity: repo = "Audacity-Studio"
      case .ovp: repo = "OVP-Studio"
      }
      return URL(string: "https://github.com/TheMarco/\(repo)/releases/tag/")!
        .appendingPathComponent(tag)
    }

    func isNewer(than installed: SuiteVersion?) -> Bool {
      guard let version = try? SuiteVersion(version, build) else { return false }
      return installed.map { version > $0 } ?? true
    }
  }

  let format: Int
  let hubProtocol: String
  let releases: [Release]

  static let invalid = SetupError("Hub couldn’t read the published update list. Try again later.")

  func available() throws -> [Product: Release] {
    guard format == 1, hubProtocol == "1.0" else { throw Self.invalid }
    #if arch(arm64)
      let arch = "arm64"
    #else
      let arch = "x86_64"
    #endif
    var result = [Product: Release]()
    for release in releases {
      guard SuiteVersion.valid(release.version), SuiteVersion.valid(release.build),
        SuiteVersion.valid(release.minimumMacOS),
        ["arm64", "x86_64"].contains(release.architecture),
        release.tag.range(of: #"^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$"#, options: .regularExpression)
          != nil
      else { throw Self.invalid }
      guard release.architecture == arch, SuiteInstaller.supported(release.minimumMacOS) else {
        continue
      }
      guard result[release.product] == nil else { throw Self.invalid }
      result[release.product] = release
    }
    return result
  }
}
