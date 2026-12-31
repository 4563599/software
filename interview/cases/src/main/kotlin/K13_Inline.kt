package com.demo.k13

import java.lang.management.ManagementFactory

/**
 * K13 内联函数
 * 场景：一个每次循环都要调用的小工具函数，参数是 lambda。
 * 看什么：不内联时每次多创建一个对象，直接数出占了多少内存；reified 能知道真实类型。
 */
fun normal(block: () -> Int): Int = block()
// 关键：编译时把内容直接抄到调用的地方
inline fun inlined(block: () -> Int): Int = block()

// 关键：不内联就不能写 is T
inline fun <reified T> List<Any>.only(): List<T> = filter { it is T }.map { it as T }

// later 会在别的线程里执行，不许直接 return
inline fun twice(first: () -> Unit, crossinline later: () -> Unit) {
    first()
    Thread { later() }.apply { start(); join() }
}

fun findBig(list: List<Int>): String {
    // forEach 是内联的，所以这里能直接结束 findBig
    list.forEach { if (it > 3) return "找到 $it" }
    return "没有"
}

/** 当前线程一共申请过多少内存 */
fun allocated(): Long = (ManagementFactory.getThreadMXBean() as com.sun.management.ThreadMXBean).getThreadAllocatedBytes(Thread.currentThread().id)

fun main() {
    println("== 调用 10 万次，多占了多少内存 ==")
    var sum = 0L
    val warm = allocated(); sum += warm % 2
    var before = allocated()
    // ① 不内联：每次都创建一个对象，用来装 i
    for (i in 0 until 100_000) sum += normal { i + 1 }
    val a = allocated() - before
    before = allocated()
    // ② 内联：等于直接写 sum += i + 1
    for (i in 0 until 100_000) sum += inlined { i + 1 }
    val b = allocated() - before
    println("  普通函数 %,10d 字节".format(a))
    println("  内联函数 %,10d 字节".format(b))

    println("\n== 从 lambda 里直接结束外面的函数 ==")
    // ③ 里面的 return 直接结束了 findBig
    println("  ${findBig(listOf(1, 2, 5, 8))}")

    println("\n== reified：运行时知道 T 是什么 ==")
    // ④ 不用传类型，它自己知道 T 是 Int
    println("  从 [1, a, 2, b] 里只要数字：${listOf(1, "a", 2, "b").only<Int>()}")
    println("  只要文字：${listOf(1, "a", 2, "b").only<String>()}")

    println("\n== crossinline：在别的线程里执行 ==")
    // ⑤ 第二个会拿到别的线程去执行，所以要写 crossinline
    twice({ println("  先执行，在 ${Thread.currentThread().name}") }, { println("  后执行，在新的线程") })

    println("\n什么时候用：参数是 lambda 的小函数。函数很长就别内联，到处抄会让包变大。" + if (sum == 0L) " " else "")
}
