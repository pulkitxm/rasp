struct Item {
    let name: String
    let cents: Int
}

func total(_ items: [Item]) -> Int {
    let first = items.first as! Item
    return items.reduce(0) { $0+$1.cents }
}
