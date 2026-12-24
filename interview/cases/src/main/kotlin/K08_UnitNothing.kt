package com.demo.k08

import java.util.concurrent.Callable

/**
 * K08 Unit、Void、Nothing
 * 场景：写一个“测用时”的函数，有返回值的和没返回值的都要能用。
 * 看什么：Kotlin 写一个就够；Java 的 void 不能当类型，要多写一遍或者 return null。
 */
fun <T> measure(name: String, block: () -> T): T {
    val start = System.nanoTime()
    val result = block()
    println("  $name 用时 ${(System.nanoTime() - start) / 1_000_000} 毫秒，返回 $result")
    return result
}

fun save() { Thread.sleep(20) }                             // 不写返回类型，就是返回 Unit
fun load(): Int { Thread.sleep(10); return 42 }

fun fail(text: String): Nothing = throw IllegalStateException(text)      // 永远不会正常返回

fun main() {
    println("== 同一个函数，两种都能用 ==")
    measure("load") { load() }                              // T 是 Int
    measure("save") { save() }                              // T 是 Unit，不用特殊处理

    println("\n== Java 的写法：没有返回值也得 return null ==")
    val task = Callable<Void?> { save(); null }             // 等于 Java 的 () -> { save(); return null; }
    println("  Callable<Void> 返回 ${task.call()}")

    println("\n== Unit 是一个真的对象，而且只有一个 ==")
    val a: Any = save()
    val b: Any = println("  （随便打印一句）")
    println("  两个没有返回值的函数，返回的是同一个 Unit 吗？${a === b}")
    println("  编译成 Java 后，save() 的返回类型是 ${Class.forName("com.demo.k08.K08_UnitNothingKt").getMethod("save").returnType}")

    println("\n== Nothing：告诉编译器“到这里就结束了” ==")
    val name: String? = "小明"
    val sure: String = name ?: fail("名字不能为空")            // 关键：fail 之后不会往下走，所以 sure 一定不为空
    println("  $sure，长度 ${sure.length}，不用再写 ?.")
    try { val empty: String? = null; println((empty ?: fail("名字不能为空")).length) } catch (e: IllegalStateException) { println("  为空时：${e.message}") }
}
