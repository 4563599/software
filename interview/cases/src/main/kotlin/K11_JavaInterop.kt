package com.demo.k11

import java.io.File
import java.io.IOException

/**
 * K11 Kotlin 和 Java 混用要注意什么
 * 场景：项目里一半 Java 一半 Kotlin，最常见的崩溃就是 Java 传来一个 null。
 * 看什么：同一个 Java 方法，三种接法，只有一种会崩；各个注解在 Java 那边的效果。
 */
class Tool {
    fun plain() = "普通"
    companion object {
        fun a() = "a"
        @JvmStatic fun b() = "b"                    // 关键：Java 里可以直接 Tool.b()
        const val MAX = 10                          // 常量，Java 里直接 Tool.MAX
    }
}

class Point { val x = 1; @JvmField val y = 2 }      // @JvmField：Java 里直接 point.y，不用 getY()

fun readFile() { throw IOException("文件没了") }
@Throws(IOException::class) fun readFileForJava() { throw IOException("文件没了") }     // 告诉 Java：要 catch

class Listener { fun onResult(text: String) = "收到 ${text.length} 个字" }              // 参数写成了不可空

fun main() {
    println("== Java 返回 null 时 ==")
    val folder = File("不存在的文件夹")                 // list() 是 Java 方法，文件夹不存在就返回 null，类型是 Array<String>!
    println("  当成不可空：" + try { val names: Array<String> = folder.list(); "${names.size} 个" } catch (e: NullPointerException) { "崩溃 NullPointerException" })
    println("  直接用：    " + try { "${folder.list().size} 个" } catch (e: NullPointerException) { "崩溃 NullPointerException" })
    val safe: Array<String>? = folder.list()         // 关键：自己写上问号，编译器就会提醒你处理
    println("  当成可空：  ${safe?.size ?: 0} 个")

    println("\n== Java 传 null 给 Kotlin 的不可空参数 ==")
    val method = Listener::class.java.getMethod("onResult", String::class.java)
    try { method.invoke(Listener(), null) } catch (e: java.lang.reflect.InvocationTargetException) {
        println("  一进方法就崩：${e.targetException.message?.substringBefore(',')}")
    }

    println("\n== Java 能怎么调 ==")
    println("  Tool 类上的静态方法：${Tool::class.java.declaredMethods.filter { java.lang.reflect.Modifier.isStatic(it.modifiers) }.map { it.name }}   ← 只有加了 @JvmStatic 的 b")
    println("  a 要写成 Tool.Companion.a()")
    println("  Point 的公开字段：${Point::class.java.fields.map { it.name }}，x 要写 getX()")

    println("\n== 异常：Kotlin 不强迫你 catch ==")
    val file = Class.forName("com.demo.k11.K11_JavaInteropKt")
    for (name in listOf("readFile", "readFileForJava")) println("  $name 声明的异常：${file.getMethod(name).exceptionTypes.map { it.simpleName }}")
    println("  没写 @Throws，Java 里写 catch (IOException) 会编译报错")
}
