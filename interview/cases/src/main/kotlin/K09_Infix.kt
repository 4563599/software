package com.demo.k09

/**
 * K09 infix 中缀函数
 * 场景：写时间、写测试断言，让代码读起来像一句话。
 * 看什么：to、until 其实都是普通函数；自己也能写；和加减号混用时谁先算。
 */
// 关键：infix、只有一个参数、是扩展函数或成员函数
infix fun Int.分(second: Int) = this * 60 + second

infix fun <T> T.应该是(expected: T) = println(if (this == expected) "  √ $this" else "  × 是 $this，应该是 $expected")

class Route(val from: String) {
    private val stops = mutableListOf(from)
    // 返回自己，就能一直写下去
    infix fun 到(stop: String) = apply { stops += stop }
    override fun toString() = stops.joinToString(" → ")
}

fun main() {
    println("== 两种写法完全一样 ==")
    // ① to 是系统写好的，两行完全一样
    println("  1 to \"一\"  → ${1 to "一"}")
    println("  1.to(\"一\") → ${1.to("一")}")

    println("\n== 自己写的 ==")
    // ② 自己写的：分
    println("  3 分 20 = ${3 分 20} 秒")
    // ③ 每次都返回自己，所以能一直写下去
    println("  " + (Route("公司") 到 "超市" 到 "家"))

    println("\n== 写测试断言 ==")
    // ④ 用来写测试
    (1 + 1) 应该是 2
    "abc".uppercase() 应该是 "ABC"
    // 小数不能直接比
    (0.1 + 0.2) 应该是 0.3

    println("\n== 谁先算：加减号比 infix 先 ==")
    // ⑤ 加号先算
    println("  1 to 2 + 3     → ${1 to 2 + 3}    等于 1 to (2 + 3)")
    println("  (1 to 2) == Pair(1, 2) → ${1 to 2 == Pair(1, 2)}    infix 比 == 先算")
    println("  拿不准就加括号")
}
