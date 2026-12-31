package com.demo.k03

/**
 * K03 List 与 MutableList
 * 场景：购物车把列表给了外面，外面不小心改了它，购物车里的东西就乱了。
 * 看什么：List 只是“不让你改”，不是“不会变”；怎样才能真正保护住。
 */
class BadCart {
    // 坏：谁都能改
    val items = mutableListOf("苹果")
}

class GoodCart {
    // 里面可以改
    private val _items = mutableListOf("苹果")
    // 关键：给外面的是一份复制品
    val items: List<String> get() = _items.toList()
    // 想加，必须走这里，可以检查
    fun add(name: String) { if (name.isNotBlank()) _items += name }
}

class HalfCart {
    private val _items = mutableListOf("苹果")
    // 只改了类型，其实还是同一个列表
    val items: List<String> get() = _items
    fun add(name: String) { _items += name }
}

fun main() {
    println("== 直接给 MutableList ==")
    val bad = BadCart()
    // ① 错：外面直接就能清空
    bad.items.clear()
    println("  外面一句 clear()，购物车就空了：${bad.items}")

    println("\n== 给 List，但还是同一个 ==")
    val half = HalfCart()
    val seen = half.items
    println("  拿到时：$seen")
    // ② 错：给的是同一个列表，手里那份跟着变
    half.add("香蕉")
    println("  购物车加了香蕉，手里那份也变了：$seen   ← 所以叫“只读”，不叫“不可变”")
    // ③ 强转一下照样能改，Java 代码连强转都不用
    (half.items as MutableList).add("偷偷加的")
    println("  强转之后能改：${half.items}")

    println("\n== 给复制品 ==")
    val good = GoodCart()
    // ④ 对：拿到的是复印件，后面怎么改都不影响
    val copy = good.items
    good.add("香蕉")
    println("  手里那份没变：$copy，购物车里：${good.items}")
    (good.items as? MutableList)?.add("偷偷加的")
    println("  改复制品，购物车没事：${good.items}")

    println("\n== 泛型的区别 ==")
    val words: List<String> = listOf("a")
    // List 只能取，所以可以当 List<Any> 用
    val anything: List<Any> = words
    println("  List<String> 可以当 List<Any>：$anything")
    println("  MutableList<String> 不行：不然就能往里面放数字了")
}
