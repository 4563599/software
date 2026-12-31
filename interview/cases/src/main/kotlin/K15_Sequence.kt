package com.demo.k15

/**
 * K15 Sequence
 * 场景：从 100 万个编号里，找前 3 个偶数的平方。
 * 看什么：打印每一步的顺序；普通集合把 100 万个全处理完，Sequence 只看了 6 个。
 */
fun main() {
    println("== 执行顺序不一样：从 1 到 4 里找第一个“平方大于 3 的” ==")
    println("  普通集合：先全部做完第一步，再做第二步")
    // ① 普通集合：四个全平方完，才开始看
    listOf(1, 2, 3, 4).map { print("    平方$it"); it * it }.first { print("    看$it"); it > 3 }
    println("\n  Sequence：一个元素走完所有步骤，找到就停")
    // ② Sequence：平方一个，看一个，找到就停
    listOf(1, 2, 3, 4).asSequence().map { print("    平方$it"); it * it }.first { print("    看$it"); it > 3 }

    println("\n\n== 100 万个里找前 3 个偶数的平方 ==")
    val list = (1..1_000_000).toList()
    var steps = 0
    // 预热
    repeat(3) { list.filter { it % 2 == 0 }.map { it.toLong() * it }.take(3) }
    var start = System.nanoTime()
    // ③ 普通集合：100 万个全处理完，只为了 3 个
    val a = list.filter { steps++; it % 2 == 0 }.map { steps++; it.toLong() * it }.take(3)
    println("  普通集合  $a  做了 %,d 步，%.2f 毫秒".format(steps, (System.nanoTime() - start) / 1e6))
    steps = 0
    start = System.nanoTime()
    // ④ 关键：最后要有 toList，不然什么都不做
    val b = list.asSequence().filter { steps++; it % 2 == 0 }.map { steps++; it.toLong() * it }.take(3).toList()
    println("  Sequence  $b  做了 %,d 步，%.2f 毫秒".format(steps, (System.nanoTime() - start) / 1e6))

    println("\n== 忘了写 toList，什么都不会执行 ==")
    var ran = false
    // ⑤ 没有写 toList，ran 还是 false
    val lazy = listOf(1, 2).asSequence().map { ran = true; it }
    println("  只写到 map：执行了吗？$ran")
    lazy.toList()
    println("  加上 toList：执行了吗？$ran")

    println("\n== 不是总是更快：10 个元素，只有一步，反复 100 万次 ==")
    val small = (1..10).toList()
    var sum = 0
    fun time(work: () -> Unit): Double { repeat(2) { work() }; val t = System.nanoTime(); work(); return (System.nanoTime() - t) / 1e6 }
    // ⑥ 数据很少时，普通集合反而快
    println("  普通集合 %.0f 毫秒".format(time { repeat(1_000_000) { sum += small.map { it + 1 }.size } }))
    println("  Sequence %.0f 毫秒".format(time { repeat(1_000_000) { sum += small.asSequence().map { it + 1 }.toList().size } }))

    println("\n== 可以没有尽头 ==")
    println("  " + generateSequence(1) { it * 2 }.takeWhile { it < 1000 }.toList())
}
