import Foundation
import Observation

/// A reminder can lead to Apps, never to a download or installer.
struct UpdateOffer: Equatable {
  let product: Product
  let version: SuiteVersion
  let installed: SuiteVersion

  var key: String { "\(product.rawValue)/\(version.version)/\(version.build)" }
  var title: String { product.name + " " + version.label(comparedTo: installed) }

  static func available(
    in entries: [LibraryEntry], published: [Product: PublishedApps.Release],
    distribution: Bool = SetupChannel.domain == "stable"
  ) -> [Self] {
    entries.compactMap { row in
      guard row.issue == nil, let current = row.installed else { return nil }
      var newest = current
      if let local = row.installer, SuiteInstaller.supported(local.minimum), local.version > newest {
        newest = local.version
      }
      if distribution, let remote = published[row.product], remote.proof != nil,
        SuiteInstaller.supported(remote.minimumMacOS),
        let release = try? SuiteVersion(remote.version, remote.build), release > newest
      {
        newest = release
      }
      guard newest > current else { return nil }
      return Self(product: row.product, version: newest, installed: current)
    }
  }
}

/// The window already polls the broker. Only the due check runs on that loop.
/// Each launch gets a fresh check, including after a long sleep or an offline start.
@MainActor @Observable final class UpdateReminders {
  private let defaults: UserDefaults
  private static let enabledKey = "automaticUpdateChecks"
  private static let snoozeKey = "deferredUpdateOffers"
  private struct Snooze: Codable, Equatable {
    let version, build: String
    let until: Date
  }
  private var deferred: [String: Snooze]
  @ObservationIgnored private var nextCheck = Date.distantPast
  @ObservationIgnored private var wasOnline = false
  var enabled: Bool {
    didSet {
      defaults.set(enabled, forKey: Self.enabledKey)
      nextCheck = .distantPast
    }
  }

  init(defaults: UserDefaults = .standard) {
    self.defaults = defaults
    enabled = defaults.object(forKey: Self.enabledKey) as? Bool ?? true
    deferred = defaults.data(forKey: Self.snoozeKey).flatMap {
      try? PropertyListDecoder().decode([String: Snooze].self, from: $0)
    } ?? [:]
  }

  func wentOffline() { wasOnline = false }

  func due(online: Bool, now: Date = Date()) -> Bool {
    // The window poll also wakes an expired reminder after a long sleep.
    if deferred.values.contains(where: { $0.until <= now }) {
      deferred = deferred.filter { $0.value.until > now }
    }
    return enabled && (now >= nextCheck || (online && !wasOnline))
  }

  func checked(online: Bool, failed: Bool = false, now: Date = Date()) {
    wasOnline = online
    nextCheck = now.addingTimeInterval(failed ? 15 * 60 : 6 * 60 * 60)
  }

  func visible(_ offers: [UpdateOffer], now: Date = Date()) -> [UpdateOffer] {
    guard enabled else { return [] }
    return offers.filter { offer in
      guard let hold = deferred[offer.product.rawValue], hold.until > now,
        let dismissed = try? SuiteVersion(hold.version, hold.build)
      else { return true }
      // Going offline can reveal an older local kit. Keep that quiet, too.
      return offer.version > dismissed
    }
  }

  func remindTomorrow(_ offers: [UpdateOffer], now: Date = Date()) {
    let tomorrow = Calendar.current.date(byAdding: .day, value: 1, to: now) ?? now
    deferred = deferred.filter { $0.value.until > now }
    for offer in offers {
      deferred[offer.product.rawValue] = Snooze(
        version: offer.version.version, build: offer.version.build, until: tomorrow)
    }
    defaults.set(try? PropertyListEncoder().encode(deferred), forKey: Self.snoozeKey)
  }
}
