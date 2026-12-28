package com.demo.k19

/**
 * K19 Any 与 Object
 * 场景：写一个“什么都能装”的列表。
 * 看什么：Any 编译后就是 Object；但方法少，也不能装 null；Any、Unit、Nothing 的位置。
 */
fun kind(x: Any?) = when (x) {
    null -> "null，只有 Any? 才能装"
    is Int -> "Int，Kotlin 里它也是 Any 的子类"
    is String -> "String，长度 ${x.length}"
    else -> x::class.simpleName
}

fun main() {
    println("== 什么都能装 ==")
    // ① 数字、文字、列表都能装，写成 Any? 连空也能装
    for (x in listOf<Any?>(1, "你好", 3.14, listOf(1), null)) println("  $x → ${kind(x)}")

    println("\n== 编译之后是什么 ==")
    // ② Any 编译后就是 Object
    println("  Any 的 Java 类型：${Any::class.java.name}")
    println("  Int 放进 Any 会变成：${(1 as Any).javaClass.name}（装箱）")

    println("\n== 方法数量 ==")
    println("  Any 只有：equals、hashCode、toString")
    // ③ Object 多出来的方法
    println("  Object 还有：${Any::class.java.methods.map { it.name }.distinct().sorted() - setOf("equals", "hashCode", "toString")}")
    // ④ 要用 wait、notify，得明确写 Object
    val lock = Object()
    Thread { Thread.sleep(50); synchronized(lock) { lock.notify() } }.start()
    synchronized(lock) { lock.wait() }
    println("  需要 wait / notify 时，写 java.lang.Object：等到了")

    println("\n== == 和 === ==")
    val a = String(charArrayOf('a')); val b = String(charArrayOf('a'))
    // ⑤ 两个“a”，内容一样，但不是同一个
    println("  a == b  → ${a == b}（比内容，会调 equals，等于 Java 的 a.equals(b)）")
    println("  a === b → ${a === b}（比是不是同一个，等于 Java 的 a == b）")

    println("\n== 最上面和最下面 ==")
    println("  Any?     最上面：所有类型都是它的子类")
    println("  Nothing  最下面：它是所有类型的子类，所以空列表能当任何列表用：${emptyList<Nothing>() as List<String>}")
}
