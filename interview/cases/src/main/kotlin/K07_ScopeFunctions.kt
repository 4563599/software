package com.demo.k07

/**
 * K07 with、apply、run、let、also
 * 场景：创建一支画笔、拼一段用户信息、处理可能为空的结果。
 * 看什么：每个函数返回的到底是“自己”还是“最后一行”；遇到空时哪些还能用。
 */
class Paint { var color = "黑"; var width = 1; override fun toString() = "画笔($color, $width)" }
data class User(val name: String, val age: Int)

fun main() {
    println("== 不用它们：paint 写了四遍 ==")
    val paint = Paint()
    paint.color = "红"
    paint.width = 4
    println("  $paint")

    println("\n== apply：返回自己，适合创建时设置 ==")
    val red = Paint().apply { color = "红"; width = 4 }              // 里面的 this 就是画笔
    println("  $red")

    println("\n== with：返回最后一行，适合拿它算点什么 ==")
    println("  " + with(User("小明", 18)) { "$name，$age 岁" })

    println("\n== 五个放一起，对同一个对象都写 { \"最后一行\" } ==")
    val p = Paint()
    println("  apply → ${p.apply { "最后一行" }}        里面叫 this，返回自己")
    println("  also  → ${p.also { "最后一行" }}        里面叫 it，  返回自己")
    println("  with  → ${with(p) { "最后一行" }}             里面叫 this，返回最后一行")
    println("  run   → ${p.run { "最后一行" }}             里面叫 this，返回最后一行")
    println("  let   → ${p.let { "最后一行" }}             里面叫 it，  返回最后一行")

    println("\n== 可能为空时 ==")
    for (user in listOf(User("小明", 18), null)) {
        println("  user?.let  → ${user?.let { "显示 ${it.name}" }}")   // 关键：为空就整段跳过
        println("  user?.run  → ${user?.run { "显示 $name" }}")
    }
    println("  with 不能写 ?.，所以可能为空时用 run")

    println("\n== also：顺便打个日志，不影响结果 ==")
    val names = listOf("甲", "乙", "丙").filter { it != "乙" }.also { println("  过滤完还有 ${it.size} 个") }.map { it + "号桩" }
    println("  $names")
}
