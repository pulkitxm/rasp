import Foundation // tail
@available(iOS 15, *)
public final class Store<T: Hashable>: NSObject, ObservableObject where T: Codable {
    @Published private(set) var items: [String: [T]] = [:], other: Int? = nil
    static let shared = Store(); lazy var x = { 1 }()
    var size: Int { get { items.count } set { print(newValue) } }
    var y = 0 { willSet { } didSet { y += 1 } }
    init?(name: String = "a", _ n: Int..., block: @escaping (T) async throws -> Void) { guard let a = b, n > 1 else { return nil }; super.init() }
    deinit { }
    func go<U>(with u: inout U, for x: some View) async throws -> (Int, String) where U: P {
        for case let .some(i) in list where i > 1 { continue }
        while true { break }; repeat { x += 1 } while x < 5
        switch value { case .a, .b(let n): fallthrough; case let .c(x, _) where x > 1: print(x); case 1...3: break; default: () }
        if let a, case .x = b, #available(iOS 15, *) { } else if a == nil { } else { }
        do { try await run() } catch let e as MyError { throw e } catch { print("\(error) \(a ?? "b")") }
        let s = """
            multi \(line)
              text
            """
        let r = #"raw "text" \#(x)"#, t = (a: 1, 2), c = a ? b : c, k = \User.name
        list.map { $0 * 2 }.filter { (x: Int) -> Bool in x > 1 }
        return (0x1F, 1_000.5e3) // end
    }
    subscript(i: Int) -> T { items[""]![i] }
}
enum E: String, CaseIterable { case a = "x", b; indirect case c(E, n: Int = 1) }
protocol P: AnyObject { associatedtype A: Q; var x: Int { get set }; static func f() -> Self }
extension Array: P where Element == Int { typealias A = Int }
#if DEBUG && os(iOS)
let debug = true
#else
let debug = false
#endif
infix operator **: MultiplicationPrecedence
struct V: View { var body: some View { VStack { Text("a").font(.title).padding(1) } } }
/* block /* nested */ */
