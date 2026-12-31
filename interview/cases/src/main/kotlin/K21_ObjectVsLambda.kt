package com.demo.k21

/**
 * K21 object 表达式与 lambda
 * 场景：给按钮设置点击监听，两种写法都行，内部有什么不同。
 * 看什么：循环里创建 3 次，得到几个不同的对象；this 指的是谁；移除监听为什么会失败。
 */
fun id(x: Any) = System.identityHashCode(x)

class Page {
    override fun toString() = "页面"
    fun byObject() = object : Runnable { override fun run() { println("    object 里的 this → ${this.javaClass.simpleName.ifEmpty { "匿名对象自己" }}") } }
    // 没有自己的 this，用的是外面的
    fun byLambda() = Runnable { println("    lambda 里的 this → $this") }
}

class Handler {
    private val waiting = mutableListOf<Runnable>()
    fun post(task: Runnable) { waiting += task }
    fun remove(task: Runnable) { waiting -= task }
    fun size() = waiting.size
}

// 关键：自己写的接口加 fun，才能用 lambda
fun interface Listener { fun onClick(text: String) }

fun main() {
    println("== 循环 3 次，创建了几个对象 ==")
    // ① object：每次一个新的
    println("  object                 ${List(3) { object : Runnable { override fun run() {} } }.map(::id).toSet().size} 个")
    // ② lambda 没用外面的变量：反复用同一个
    println("  lambda，没用外面的变量 ${List(3) { Runnable { println() } }.map(::id).toSet().size} 个   ← 反复用同一个，省内存")
    // ③ lambda 用了外面的 i：每次一个新的
    println("  lambda，用了外面的变量 ${List(3) { i -> Runnable { println(i) } }.map(::id).toSet().size} 个   每次要存不同的 i")

    println("\n== this 指谁 ==")
    // ④ this 是它自己，还是页面
    Page().byObject().run()
    Page().byLambda().run()

    println("\n== 移除监听 ==")
    val handler = Handler()
    val name = "小明"
    handler.post(Runnable { println(name) })
    // ⑤ 错：内容一样，但是另一个对象，移除不掉
    handler.remove(Runnable { println(name) })
    println("  写两遍一样的 lambda：还剩 ${handler.size()} 个，没有移除掉")
    // ⑥ 关键：先存成变量，添加和移除用同一个
    val task = Runnable { println(name) }
    handler.post(task)
    handler.remove(task)
    println("  存成变量再移除：还剩 ${handler.size()} 个（剩的是上面那个）")

    println("\n== 自己写的接口 ==")
    // ⑦ 自己写的接口，加了 fun 才能这样写
    val listener = Listener { println("  点了 $it") }
    listener.onClick("充电")
    println("  接口有两个方法时，只能用 object")
}
