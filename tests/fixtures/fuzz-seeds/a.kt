@file:JvmName("A")
package com.example // tail

import kotlin.math.*
import java.util.Date as JDate

/** KDoc [User] */
@Serializable
data class User(val id: Int, var name: String? = null, private vararg val tags: String) : Base(id), Named by other {
    companion object { const val X = 1_000L; @JvmStatic fun make() = User(1) }
    init { require(id > 0) { "bad $id ${name?.length ?: 0}" } }
    val lazyValue by lazy { 1 }
    var size: Int = 0
        get() = field * 2
        private set(value) { field = value }
    override fun equals(other: Any?): Boolean = other is User && other.id == id
}
sealed interface Shape<out T : Any> { object None : Shape<Nothing>; enum class E(val n: Int) { A(1), B(2); fun f() = n } }
suspend inline fun <reified T, R> List<T>.go(crossinline block: suspend (T) -> R, n: Int = 3,): R where T : Any {
    val (a, _) = pair
    for (i in 0 until 10 step 2) { if (i == 3) continue else break }
    label@ while (true) { do { x++ } while (x < 5); return@label }
    val r = when (val x = n) { 1, 2 -> "a"; in 3..5 -> { "b" } is String -> "c"; else -> throw E() }
    list.filter { it > 1 }.map { x -> x * 2 }.forEach(::println)
    val s = """
        raw $n ${n + 1}
    """.trimIndent()
    try { risky() } catch (e: Exception) { null } finally { }
    val f: (Int) -> Unit = { }; val o = object : A(), B { }; a!!.b?.c ?: return x as? Y
    return if (n > 1) block(this[0]) else TODO()
}
typealias H = Map<String, List<Int>>
