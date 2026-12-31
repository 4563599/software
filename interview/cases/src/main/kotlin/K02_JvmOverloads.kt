package com.demo.k02

/**
 * K02 @JvmOverloads
 * 场景：Kotlin 写的 toast 有默认参数，同事在 Java 里只想传一个文字，却编译不过。
 * 看什么：用反射列出真正生成了哪些方法，加不加注解一目了然。
 */
class Plain { fun toast(text: String, long: Boolean = false, gravity: Int = 0) = "$text $long $gravity" }

class WithOverloads {
    // 关键：多生成几个参数少的方法，给 Java 用
    @JvmOverloads
    fun toast(text: String, long: Boolean = false, gravity: Int = 0) = "$text $long $gravity"
}

// 自定义 View 常见的写法：一次生成三个构造方法
class FakeView @JvmOverloads constructor(val context: String, val attrs: String? = null, val style: Int = 0)

fun methods(type: Class<*>) = type.declaredMethods.filter { it.name == "toast" }.sortedBy { it.parameterCount }
    .joinToString("\n") { "    toast(" + it.parameterTypes.joinToString { p -> p.simpleName } + ")" }

fun main() {
    println("== Java 能看到的方法 ==")
    // ① 不加注解：Java 只看得到 1 个方法
    println("  不加注解：\n${methods(Plain::class.java)}")
    // ② 加了注解：看得到好几个
    println("  加了注解：\n${methods(WithOverloads::class.java)}")
    println("  规则：从最后一个默认参数开始，一个个去掉。所以没有 toast(String, int)")

    println("\n== 模拟 Java 只传一个参数 ==")
    for (type in listOf(Plain::class.java, WithOverloads::class.java)) {
        val result = try {
            // ③ 像 Java 那样，只传一个参数去调
            type.getMethod("toast", String::class.java).invoke(type.getDeclaredConstructor().newInstance(), "你好").toString()
        } catch (e: NoSuchMethodException) { "找不到这个方法，Java 里就是编译报错" }
        println("  ${type.simpleName}：$result")
    }

    println("\n== 自定义 View 的构造方法 ==")
    FakeView::class.java.constructors.filter { !it.isSynthetic }.sortedBy { it.parameterCount }.forEach { println("    View(" + it.parameterTypes.joinToString { p -> p.simpleName } + ")") }
    println("  系统从 XML 创建时，要用两个参数的那个，没有就会崩")

    println("\n== Kotlin 里不需要它，可以只写想改的参数 ==")
    // ④ Kotlin 里可以跳过中间的，直接写名字
    println("  ${Plain().toast("你好", gravity = 17)}")
}
