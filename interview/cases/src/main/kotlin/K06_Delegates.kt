package com.demo.k06

import kotlin.properties.Delegates
import kotlin.reflect.KProperty

/**
 * K06 委托属性
 * 场景：设置页。想像改普通变量一样改设置，但要自动存起来、自动刷新界面。
 * 看什么：by lazy 什么时候才执行；自己写一个委托，赋值就等于存进文件。
 */
// 模拟 SharedPreferences
val disk = mutableMapOf<String, Any>()

// 自己写的委托，只要有这两个方法
class Saved<T : Any>(private val default: T) {
    @Suppress("UNCHECKED_CAST")
    // 关键：读属性时会走到这里
    operator fun getValue(owner: Any?, property: KProperty<*>): T {
        println("      读 ${property.name}")
        return disk[property.name] as T? ?: default
    }
    // 关键：赋值时会走到这里
    operator fun setValue(owner: Any?, property: KProperty<*>, value: T) {
        println("      存 ${property.name} = $value")
        disk[property.name] = value
    }
}

class Settings {
    // 名字就是 key，不用写字符串
    var current by Saved(16)
    var night by Saved(false)
    val database by lazy { println("      正在打开数据库（只有一次）"); "数据库" }
    var percent by Delegates.observable(80) { _, old, new -> println("      界面刷新：$old → $new") }
    // 返回 false 就不让改
    var limit by Delegates.vetoable(32) { _, _, new -> new in 6..32 }
}

// 从 Map 里按名字取
class FromMap(map: Map<String, Any>) { val host: String by map; val port: Int by map }

fun main() {
    val settings = Settings()
    println("== 自己写的委托：看起来是普通变量 ==")
    println("    默认值 ${settings.current}")
    // ① 看起来是赋值，其实走进了 setValue
    settings.current = 32
    println("    新的对象也能读到 ${Settings().current}，因为已经存下来了")
    println("    存的内容 $disk")

    println("\n== by lazy：第一次用到才执行 ==")
    println("    还没用到")
    // ② 第一次用：这时才打开数据库
    println("    第一次 ${settings.database}")
    // ③ 第二次用：直接用上次的结果
    println("    第二次 ${settings.database}")

    println("\n== observable：改了就通知；vetoable：不合格不让改 ==")
    // ④ 改了就通知
    settings.percent = 100
    // ⑤ 不合格，不让改
    settings.limit = 99
    println("    把上限改成 99，结果还是 ${settings.limit}")

    println("\n== 从 Map 里取 ==")
    val config = FromMap(mapOf("host" to "a.com", "port" to 443))
    println("    ${config.host}:${config.port}")

    println("\n== 原理：编译器多生成了一个变量 ==")
    Settings::class.java.declaredFields.forEach { println("    ${it.name}：${it.type.simpleName}") }
}
