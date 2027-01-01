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

  static let endpoint = URL(
    string: "https://themarco.github.io/NeuralCreativeSuite/macos-updates.json")!
  static let limit = 32_768
  static let invalid = SetupError("Hub couldn’t read the published update list. Try again later.")

  static func available(_ data: Data) throws -> [Product: Release] {
    guard data.count <= limit, let index = try? JSONDecoder().decode(Self.self, from: data),
      index.format == 1, index.hubProtocol == "1.0"
    else { throw invalid }
    #if arch(arm64)
      let arch = "arm64"
    #else
      let arch = "x86_64"
    #endif
    var result = [Product: Release]()
    for release in index.releases {
      guard SuiteVersion.valid(release.version), SuiteVersion.valid(release.build),
        SuiteVersion.valid(release.minimumMacOS),
        ["arm64", "x86_64"].contains(release.architecture),
        release.tag.range(of: #"^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$"#, options: .regularExpression)
          != nil
      else { throw invalid }
      guard release.architecture == arch, SuiteInstaller.supported(release.minimumMacOS) else {
        continue
      }
      guard result[release.product] == nil else { throw invalid }
      result[release.product] = release
    }
    return result
  }

  static func check() async throws -> [Product: Release] {
    let config = URLSessionConfiguration.ephemeral
    config.urlCache = nil
    config.httpCookieStorage = nil
    config.urlCredentialStorage = nil
    config.timeoutIntervalForRequest = 12
    config.timeoutIntervalForResource = 15
    let session = URLSession(configuration: config, delegate: SameSite(), delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    let (bytes, response) = try await session.bytes(from: endpoint)
    guard let http = response as? HTTPURLResponse, http.statusCode == 200, http.url == endpoint,
      http.expectedContentLength <= Int64(limit)
    else { throw invalid }
    var data = Data()
    for try await byte in bytes {
      guard data.count < limit else { throw invalid }
      data.append(byte)
    }
    return try available(data)
  }

  private final class SameSite: NSObject, URLSessionTaskDelegate {
    func urlSession(
      _ session: URLSession, task: URLSessionTask,
      willPerformHTTPRedirection response: HTTPURLResponse,
      newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
    ) { completionHandler(nil) }
  }
}
