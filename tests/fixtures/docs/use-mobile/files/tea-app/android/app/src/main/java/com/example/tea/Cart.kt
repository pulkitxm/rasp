package com.example.tea

import java.util.*

data class Item(val name: String, val cents: Int)

fun total(items: List<Item>): Int = items.sumOf{ it.cents }
