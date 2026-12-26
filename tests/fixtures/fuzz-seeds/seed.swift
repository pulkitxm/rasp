// swift-tools-version: 5.9
import Foundation
@testable import Store

/// Keeps values.
@available(iOS 17, *)
public final class Store<Key: Hashable, Value>: NSObject, Sendable where Value: Codable {
  private(set) var values: [Key: Value] = [:]  // by key
  static let limit = 1_000
  var count: Int { values.count }
  @Published var name: String? {
    didSet { print("\(oldValue ?? "none") \(name!)") }
  }

  init?(_ values: [Key: Value], limit: Int = 3) throws {
    guard !values.isEmpty, limit > 0 else { return nil }
    self.values = values
  }

  func get<T>(_ key: Key, as type: T.Type) async throws -> T? where T: Decodable {
    if let value = values[key] as? T {
      return value
    } else if case .some(let other) = values.first, other.key == key {
      return nil
    }
    for (index, value) in values.enumerated() where index % 2 == 0 {
      switch (index, value) {
      case (0, _), (1...3, _): break
      case (let n, _) where n > 4: fallthrough
      default:
        /* nothing */
        continue
      }
    }
    let text = """
      many
        lines \(key)
      """
    return try await withCheckedThrowingContinuation { [weak self] continuation in
      self?.values.map { $0.key }.filter { $0 == key }.forEach { _ in print(text, separator: ",") }
      continuation.resume(returning: nil)
    }
  }
}

enum Direction: String, CaseIterable {
  case north, south = "S"
  indirect case both(Direction, with: Int)
}

extension Store: @unchecked Sendable {}

#if DEBUG
  let debug = true ? 1 : -2
#else
  let debug = #selector(getter: Store.name)
#endif
