package com.demo.k10

import java.lang.reflect.Modifier

/**
 * K10 可见性修饰符
 * 场景：写一个网络模块，有些给所有人用，有些只给自己模块用。
 * 看什么：编译成 Java 之后各自变成了什么；internal 在 Java 里名字会变得很怪。
 */
// 写在文件最外层的 private：Java 没有这种写法
private fun fileOnly() = "只有这个文件能用"

open class Api {
    // 不写就是 public；Java 不写是“同一个包”
    val anyone = "谁都能用"
    internal val sameModule = "同一个模块"
    // Java 的 protected 同一个包也能用，Kotlin 不行
    protected val children = "自己和子类"
    private val me = "只有自己"
    var count = 0
        // 关键：外面能看，不能改
        private set

    fun add() { count++ }
    fun all() = listOf(anyone, sameModule, children, me)
    // 默认是静态的内部类
    class Nested
}

// 子类能用 protected
class Child : Api() { fun peek() = children }

fun main() {
    val api = Api()
    println("== 从外面能用到哪些 ==")
    // ① 不写修饰符，谁都能用
    println("  api.anyone       ${api.anyone}")
    println("  api.sameModule   ${api.sameModule}（换个模块就编译不过）")
    // ② protected：从外面拿不到，子类 Child 可以
    println("  api.children     编译报错，要子类才行：${Child().peek()}")
    println("  api.me           编译报错")
    println("  fileOnly()       ${fileOnly()}")

    println("\n== 能看不能改 ==")
    // ③ 只能通过 add() 改，不能直接赋值
    api.add(); api.add()
    println("  api.count = ${api.count}；写 api.count = 100 会编译报错")

    println("\n== 编译成 Java 之后 ==")
    // ④ 列出 Java 看到的名字和修饰符
    Api::class.java.declaredMethods.filter { it.name.startsWith("get") }.sortedBy { it.name }.forEach {
        println("  %-22s %s".format(it.name, Modifier.toString(it.modifiers)))
    }
    println("  internal 变成 public，但名字后面加了 \$模块名，提醒 Java 的人别用")

    println("\n  Kotlin            Java")
    println("  不写 = public     不写 = 同一个包")
    println("  internal          没有")
    println("  protected         多了“同一个包也能用”")
}
