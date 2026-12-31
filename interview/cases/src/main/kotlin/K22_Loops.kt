package com.demo.k22

/**
 * K22 集合遍历
 * 场景：打印充电桩列表，有的要下标，有的要跳过，有的要边看边删。
 * 看什么：八种写法的输出；return 在 forEach 里会直接结束整个函数。
 */
fun skip() { listOf(1, 2, 3).forEach { if (it == 2) return@forEach; print(" $it") } ; print("  后面的代码执行了") }
fun stopAll() { listOf(1, 2, 3).forEach { if (it == 2) return; print(" $it") } ; print("  后面的代码执行了") }

fun main() {
    val list = listOf("甲", "乙", "丙", "丁")
    fun show(name: String, block: () -> Unit) { print("  %-26s".format(name)); block(); println() }

    println("== 八种写法 ==")
    // ① 只要内容
    show("for (x in list)") { for (x in list) print(" $x") }
    show("for (i in list.indices)") { for (i in list.indices) print(" $i${list[i]}") }
    // ② 还要下标
    show("withIndex()") { for ((i, x) in list.withIndex()) print(" $i$x") }
    show("forEach { }") { list.forEach { print(" $it") } }
    show("forEachIndexed") { list.forEachIndexed { i, x -> print(" $i$x") } }
    // ③ 倒着来
    show("downTo") { for (i in list.lastIndex downTo 0) print(" ${list[i]}") }
    show("step 2") { for (i in 0 until list.size step 2) print(" ${list[i]}") }
    show("Map") { for ((k, v) in mapOf("甲" to 7, "乙" to 60)) print(" $k=$v") }

    println("\n== 跳过和停止 ==")
    // ④ 只跳过这一个，后面继续
    show("return@forEach 跳过") { skip() }
    // ⑤ 关键：最容易搞错，整个函数都结束了
    show("return 整个函数结束") { stopAll() }
    show("for + break 停止") { for (x in 1..3) { if (x == 2) break; print(" $x") }; print("  后面的代码执行了") }

    println("\n== 边遍历边删 ==")
    val a = mutableListOf(1, 2, 3, 4, 5)
    // ⑥ 错：一边看一边删，会崩
    println("  for 里 remove：" + try { for (x in a) if (x > 2) a.remove(x); a.toString() } catch (e: ConcurrentModificationException) { "崩溃 ConcurrentModificationException" })
    val b = mutableListOf(1, 2, 3, 4, 5)
    // ⑦ 对：交给 removeAll
    b.removeAll { it > 2 }
    println("  removeAll：$b")

    println("\n== 不只是遍历时，用更明确的 ==")
    val power = listOf(7, 60, 120, 7)
    println("  过滤 ${power.filter { it > 10 }}，转换 ${power.map { "${it}kW" }}，求和 ${power.sum()}，分组 ${power.groupBy { if (it > 10) "快充" else "慢充" }}")
}
