package com.demo.cases

import android.os.Parcel
import android.os.Parcelable
import com.demo.*
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.ObjectInputStream
import java.io.ObjectOutputStream
import java.io.Serializable

/**
 * A47 Serializable 与 Parcelable
 * 场景：把 1000 个订单传给另一个页面，两种办法各要多久、占多大？
 */
class A47_Parcels : CasePage() {
    // 什么都不用写，靠反射
    data class OrderS(val id: Int, val name: String, val price: Double) : Serializable

    // 要自己写；项目里加上 @Parcelize 就能自动生成
    data class OrderP(val id: Int, val name: String, val price: Double) : Parcelable {
        // 关键：读的顺序，必须和写的一样
        constructor(from: Parcel) : this(from.readInt(), from.readString()!!, from.readDouble())
        override fun writeToParcel(to: Parcel, flags: Int) { to.writeInt(id); to.writeString(name); to.writeDouble(price) }
        override fun describeContents() = 0
        companion object CREATOR : Parcelable.Creator<OrderP> { override fun createFromParcel(from: Parcel) = OrderP(from); override fun newArray(size: Int) = arrayOfNulls<OrderP>(size) }
    }

    override fun build() {
        val time = bars(); val size = bars()
        fun compare(count: Int) = work {
            val a = List(count) { OrderS(it, "订单 $it", 9.9) }; val b = List(count) { OrderP(it, "订单 $it", 9.9) }
            var bytesA = 0; var bytesB = 0; var same = true
            // ① Serializable：靠反射，一个个字段去找
            fun serial() { val out = ByteArrayOutputStream(); ObjectOutputStream(out).use { it.writeObject(ArrayList(a)) }; bytesA = out.size(); same = same && ObjectInputStream(ByteArrayInputStream(out.toByteArray())).readObject() == a }
            // ② Parcelable：按写好的顺序存、取
            fun parcel() { val box = Parcel.obtain(); try { box.writeTypedList(b); bytesB = box.dataSize(); box.setDataPosition(0); same = same && box.createTypedArrayList(OrderP.CREATOR) == b } finally { box.recycle() } }
            val rounds = 20_000 / count.coerceAtLeast(10)
            fun ms(work: () -> Unit): Double { repeat(rounds) { work() }; val start = System.nanoTime(); repeat(rounds) { work() }; return (System.nanoTime() - start) / 1e6 / rounds }
            // ③ 各跑很多遍，算一次要多久
            val timeA = ms(::serial); val timeB = ms(::parcel)
            ui {
                time.put("Serializable 用时", timeA, "%.3f 毫秒".format(timeA), C.red); time.put("Parcelable 用时", timeB, "%.3f 毫秒".format(timeB), C.green)
                size.put("Serializable 大小", bytesA.toDouble(), "$bytesA 字节", C.red); size.put("Parcelable 大小", bytesB.toDouble(), "$bytesB 字节", C.green)
            }
            log("$count 个订单：Serializable 的用时是 Parcelable 的 %.1f 倍，内容都一样：$same".format(timeA / timeB))
        }
        buttons("传 1 个订单，来回一趟" to { compare(1) }, "传 1000 个订单" to { compare(1000) }, "读的顺序写反了" to {
            val box = Parcel.obtain()
            box.writeInt(7); box.writeString("订单")
            box.setDataPosition(0)
            // ④ 顺序反了，拿到的全是乱的
            bad("先读文字、再读数字：“${box.readString()}”、${box.readInt()}，全乱了")
            box.recycle()
        })
        text("在手机的内存里传（页面之间、进程之间）用 Parcelable。\n要存进文件、发到网络，不能用 Parcelable，因为系统升级后格式可能变；用 JSON 或 Serializable。\n\nSerializable 慢，是因为要反射，还会产生很多临时对象。它还要写上类名和字段名，但同一个类只写一次，所以传 1 个时差得多，传 1000 个时就差不多大了。")
    }
}
