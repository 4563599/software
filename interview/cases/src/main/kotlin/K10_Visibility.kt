package com.demo.k10

import java.lang.reflect.Modifier

/**
 * K10 可见性修饰符
 * 场景：写一个网络模块，有些给所有人用，有些只给自己模块用。
 * 看什么：编译成 Java 之后各自变成了什么；internal 在 Java 里名字会变得很怪。
 */
private fun fileOnly() = "只有这个文件能用"                 // 写在文件最外层的 private：Java 没有这种写法

open class Api {
    val anyone = "谁都能用"                                 // 不写就是 public；Java 不写是“同一个包”
    internal val sameModule = "同一个模块"
    protected val children = "自己和子类"                    // Java 的 protected 同一个包也能用，Kotlin 不行
    private val me = "只有自己"
    var count = 0
        private set                                          // 关键：外面能看，不能改

    fun add() { count++ }
    fun all() = listOf(anyone, sameModule, children, me)
    class Nested                                             // 默认是静态的内部类
}

class Child : Api() { fun peek() = children }                // 子类能用 protected

fun main() {
    val api = Api()
    println("== 从外面能用到哪些 ==")
    println("  api.anyone       ${api.anyone}")
    println("  api.sameModule   ${api.sameModule}（换个模块就编译不过）")
    println("  api.children     编译报错，要子类才行：${Child().peek()}")
    println("  api.me           编译报错")
    println("  fileOnly()       ${fileOnly()}")

    println("\n== 能看不能改 ==")
    api.add(); api.add()
    println("  api.count = ${api.count}；写 api.count = 100 会编译报错")

    println("\n== 编译成 Java 之后 ==")
    Api::class.java.declaredMethods.filter { it.name.startsWith("get") }.sortedBy { it.name }.forEach {
        println("  %-22s %s".format(it.name, Modifier.toString(it.modifiers)))
    }
    println("  internal 变成 public，但名字后面加了 \$模块名，提醒 Java 的人别用")

    println("\n  Kotlin            Java")
    println("  不写 = public     不写 = 同一个包")
    println("  internal          没有")
    println("  protected         多了“同一个包也能用”")
}
