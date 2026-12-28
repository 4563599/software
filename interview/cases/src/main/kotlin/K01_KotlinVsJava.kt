package com.demo.k01

/**
 * K01 Kotlin 有哪些特性
 * 场景：同一个需求“找出在线的桩，按功率排，打印名字”，先用 Java 的写法，再用 Kotlin 的写法。
 * 看什么：结果一样，代码少一大半；而且少写的正好是最容易出错的部分。
 */

// ---------- 按 Java 的习惯写 ----------
class JavaStyleCharger(private val name: String?, private val power: Int, private val online: Boolean) {
    fun getName(): String? = name
    fun getPower(): Int = power
    fun isOnline(): Boolean = online
    override fun equals(other: Any?): Boolean = other is JavaStyleCharger && other.name == name && other.power == power && other.online == online
    override fun hashCode(): Int = (name?.hashCode() ?: 0) * 31 + power
    override fun toString(): String = "JavaStyleCharger(name=$name, power=$power, online=$online)"
}

fun javaStyle(list: List<JavaStyleCharger>): String {
    val online = ArrayList<JavaStyleCharger>()
    for (item in list) if (item.isOnline()) online.add(item)
    online.sortWith(object : Comparator<JavaStyleCharger> {
        override fun compare(a: JavaStyleCharger, b: JavaStyleCharger): Int = b.getPower() - a.getPower()
    })
    val text = StringBuilder()
    for (item in online) {
        if (text.isNotEmpty()) text.append("、")
        if (item.getName() != null) text.append(item.getName()) else text.append("未命名")
    }
    return text.toString()
}

// ---------- Kotlin 的写法 ----------
// 一行顶上面 9 行；还有默认值
data class Charger(val name: String?, val power: Int, val online: Boolean = true)

fun kotlinStyle(list: List<Charger>) =
    // 空安全：不处理 null 就编译不过
    list.filter { it.online }.sortedByDescending { it.power }.joinToString("、") { it.name ?: "未命名" }

// 扩展函数：给已有的类加方法，不用写 Utils
fun Int.toKw() = "$this kW"

// when 加智能转换：判断完类型，直接就能用
fun describe(x: Any?): String = when (x) {
    null -> "空"
    // 不用再写 (Charger) x
    is Charger -> "桩，${x.power.toKw()}"
    is List<*> -> "列表，${x.size} 个"
    in 1..9 -> "一位数"
    else -> x.toString()
}

fun main() {
    println("== 同一个需求，两种写法 ==")
    // ① 同样的四个桩，用 Java 的习惯写
    println("  Java 的写法   ${javaStyle(listOf(JavaStyleCharger("甲", 7, true), JavaStyleCharger("乙", 60, true), JavaStyleCharger(null, 120, true), JavaStyleCharger("丁", 7, false)))}")
    val list = listOf(Charger("甲", 7), Charger("乙", 60), Charger(null, 120), Charger("丁", 7, online = false))
    // ② 用 Kotlin 写，结果一样
    println("  Kotlin 的写法 ${kotlinStyle(list)}")
    println("  前者 20 多行，后者 2 行")

    println("\n== 智能转换和扩展函数 ==")
    // ③ 传进去的类型不一样，when 自己分得清
    for (x in listOf(null, list[1], list, 5, "你好")) println("  ${describe(x)}")

    println("\n== 其他特性在哪看 ==")
    println("  空安全 K18　数据类 K05　协程 K16　委托 K06　默认参数 K02　单例 K04")
}
