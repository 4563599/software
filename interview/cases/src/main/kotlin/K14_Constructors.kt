package com.demo.k14

/**
 * K14 构造方法
 * 场景：创建一个用户，顺便检查参数。
 * 看什么：init、属性、次构造方法谁先执行；父类构造时调用子类方法，val 也会是 null。
 */
fun say(text: String): String { println("    $text"); return text }

// id 前面没有 val：只是参数，方法里用不了
class Order(id: Int) {
    init { say("1. 第一个 init，id=$id") }
    val a = say("2. 属性 a")
    init { say("3. 第二个 init，这时 a=$a") }
    // 次构造方法必须先调主构造方法
    constructor(text: String) : this(text.toInt()) {
        say("4. 次构造方法里的代码")
    }
}

// 默认参数，多数时候不用写次构造方法
class User(val name: String, val age: Int = 18) {
    // 主构造方法没有方法体，检查写在 init
    init { require(age >= 0) { "年龄不能是负数：$age" } }
}

open class Parent {
    // 坏：调了能被重写的方法
    init { println("    父类构造时调用 show()："); show() }
    open fun show() {}
}

class Child : Parent() {
    // 这时还没轮到它
    private val text: String = "hi".trim()
    override fun show() {
        @Suppress("SENSELESS_COMPARISON")
        println("      子类的 text = $text" + if (text == null) "   ← 声明的是不可空的 val，却是 null！" else "")
    }
}

fun main() {
    println("== 执行顺序 ==")
    // ① 走次构造方法，看打印的顺序
    Order("7")

    println("\n== 默认参数和检查 ==")
    // ② 不传年龄就是 18
    println("    ${User("小明").age} 岁，${User("小红", 20).age} 岁")
    // ③ 不合格，创建就失败
    try { User("小刚", -1) } catch (e: IllegalArgumentException) { println("    创建失败：${e.message}") }

    println("\n== 坑：父类的 init 里调用子类重写的方法 ==")
    // ④ 先创建父类，这时子类的 text 还没有赋值
    Child().show()
    println("    创建完之后再调就正常。所以父类构造时，不要调用 open 的方法。")
}
