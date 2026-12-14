/* =====================================================================
   MÁY CHỤP CẮT LỚP QUANG HỌC - BẢN ĐẦY ĐỦ (Tổ 4, lớp 12A8)
   OpenSCAD: F5 để xem; View > Animate (FPS 10, Steps 100) để xem chạy.

   NGUYÊN LÝ: laser bắn song song trục Y -> xuyên qua phantom trên bàn xoay
   -> bàn xoay gắn xe trượt chạy ngang trục X (tịnh tiến) -> tia ló rọi lên
   màn giấy -> WEBCAM chụp màn, đọc cường độ vùng ROI để tính
   p = -ln(I/I0). Sinogram p(theta, s) -> FBP bằng Python/OpenCV.

   BẢN NÀY GỒM:
     1. Khung đơn giản: đế ván + 2 khối gỗ, 2 thanh Ø8 + vít me T8 + NEMA17
     2. Bàn xoay gắn trực tiếp trục NEMA17
     3. Laser + tấm khe hẹp + màn giấy + WEBCAM
     4. HỆ NÂNG THỦ CÔNG bằng tấm đệm (đổi biến `slice` để chụp lát cắt khác)
     5. TẤM CHE SÁNG TRONG SUỐT (hộp bao ngoài + ống che webcam)

   VẬT LIỆU GIA CÔNG:
     - Đế: MDF/gỗ dán 400 x 300 x 10      - Khối đỡ: gỗ 15 x 100 x 40 (x2)
     - Tấm xe: MDF/acrylic 100 x 100 x 6  - Giá LM8UU: 26 x 24 x 24 (x4)
     - Tấm đệm nâng: acrylic Ø64 x 5 mm (x4-5 tấm)
     - Hộp che sáng: acrylic/PET trong 3 mm phủ phim cản sáng, hoặc
       tấm trong suốt + vải/bìa đen phủ ngoài khi đo (xem ghi chú cuối)
   ===================================================================== */

part = "assembly";   // "assembly" | "carriage_plate" | "rail_block" | "shim"
animate      = true;
s_manual     = 0;    // -50..50 mm khi animate=false
theta_manual = 0;    // độ
slice        = 0;    // lát cắt thứ mấy: 0..4 (mỗi lát thêm 1 tấm đệm)
show_beam    = true;
show_enclosure = true;   // hộp che sáng trong suốt
open_front     = false;  // true: bỏ mặt trước để nhìn/thao tác
show_shield    = true;   // ống che màn + webcam
$fn = 36;

// ----------------------------- THAM SỐ -------------------------------
fx = 400; fy = 300; bt = 10;
cx = fx/2; cy = fy/2;

rod_d = 8; rod_off = 35; rod_half = 120;
rod_z = bt + 24;
blk_t = 15; blk_in = 105; blk_h = 40; blk_w = 100;
stroke = 50;                    // hành trình ±50 mm

car_t = 6;
car_z = rod_z + 12;
P     = car_z + car_t;

plat_z = 44; plat_d = 70; plat_t = 4;
phan_d = 60; phan_h = 80;
shim_t = 5; shim_d = 64;        // hệ nâng: bước 5 mm/lát
beam_z = P + plat_z + plat_t + phan_h/2;   // laser cố định ở lát 0

laser_y  = 40;
slit_y   = 90;
screen_y = 205;
cam_y    = 275;

enc_h = 190; wall = 3;          // hộp che sáng

s     = animate ? stroke*sin($t*360) : s_manual;
theta = animate ? $t*360*4          : theta_manual;

module cylx(d,l){ rotate([0,90,0]) cylinder(d=d,h=l); }
module cyly(d,l){ rotate([-90,0,0]) cylinder(d=d,h=l); }

module nema17(h=40){
  color("dimgray") translate([-21,-21,0]) cube([42,42,h]);
  color("silver") cylinder(d=5,h=h+22);
}

// ------------------------- CHI TIẾT GIA CÔNG -------------------------
module rail_block(){
  color("burlywood") difference(){
    translate([0,-blk_w/2,0]) cube([blk_t,blk_w,blk_h]);
    for(y=[-rod_off,rod_off]) translate([-1,y,rod_z-bt]) cylx(rod_d+0.2,blk_t+2);
    translate([-1,0,rod_z-bt]) cylx(9,blk_t+2);
  }
}

module carriage_plate(){
  color("peru") difference(){
    translate([-50,-50,0]) cube([100,100,car_t]);
    translate([0,0,-1]) cylinder(d=24,h=car_t+2);
    for(ix=[-1,1],iy=[-1,1]) translate([ix*15.5,iy*15.5,-1]) cylinder(d=3.4,h=car_t+2);
  }
}

module shim(){            // tấm đệm nâng, có lỗ trục Ø8
  color("lightsteelblue") difference(){
    cylinder(d=shim_d,h=shim_t);
    translate([0,0,-1]) cylinder(d=8.4,h=shim_t+2);
  }
}

// ----------------------------- LẮP RÁP -------------------------------
module base(){ color("tan") cube([fx,fy,bt]); }

module linear_stage(){
  for(y=[-rod_off,rod_off]) color("lightgray")
    translate([cx-rod_half,cy+y,rod_z]) cylx(rod_d,2*rod_half);
  translate([cx+blk_in,cy,bt]) rail_block();
  translate([cx-blk_in,cy,bt]) mirror([1,0,0]) rail_block();
  color("gold") translate([cx-118,cy,rod_z]) cylx(8,250);
  translate([cx+185,cy,rod_z]) rotate([0,-90,0]) nema17(40);
  color("slategray") translate([cx+120,cy,rod_z]) cylx(19,25);
  color("burlywood") translate([cx+140,cy-25,bt]) {
    cube([5,50,48]); translate([-30,0,0]) cube([35,50,4]);
  }
  color("red") translate([cx-blk_in-8,cy+30,bt+30]) cube([8,6,12]);
}

module carriage(){
  translate([cx+s,cy,0]){
    for(ox=[-25,25],oy=[-rod_off,rod_off])
      color("burlywood") translate([ox-13,oy-12,rod_z-12]) cube([26,24,24]);
    color("goldenrod") translate([-7.5,0,rod_z]) cylx(22,15);
    color("burlywood") translate([-10,-12,rod_z]) cube([20,24,12]);
    translate([0,0,car_z]) carriage_plate();
    translate([0,0,P]) nema17(40);
    rotate(theta) {
      color("darkorange") translate([0,0,P+plat_z]) cylinder(d=plat_d,h=plat_t);
      for(i=[0:slice-1]) translate([0,0,P+plat_z+plat_t+i*shim_t]) shim();   // hệ nâng
      translate([0,0,P+plat_z+plat_t+slice*shim_t]) phantom();
    }
  }
}

module phantom(){
  color([0.8,0.9,1,0.35]) cylinder(d=phan_d,h=phan_h);
  color([0.35,0.1,0.05]) {
    translate([10,6,2])   cylinder(d=14,h=phan_h-4);
    translate([-12,-8,2]) cylinder(d=9, h=phan_h-4);
    translate([-4,16,2])  cylinder(d=6, h=phan_h-4);
  }
}

module optics(){
  color("burlywood") translate([cx-25,laser_y-20,bt]) cube([50,20,beam_z-bt+15]);
  color("red") translate([cx,laser_y,beam_z]) cyly(10,30);
  color("black") translate([cx-15,slit_y,bt]) difference(){
    cube([30,2,beam_z-bt+15]);
    translate([15,-1,beam_z-bt]) cyly(1.2,4);
  }
  color([1,1,0.9,0.8]) translate([cx-25,screen_y,bt]) cube([50,2,beam_z-bt+25]);   // màn giấy
  color("burlywood") translate([cx-20,cam_y+3,bt]) cube([40,20,beam_z-15-bt]);     // đế webcam
  color("dimgray")   translate([cx-30,cam_y,beam_z-15]) cube([60,25,30]);          // webcam
  color("black")     translate([cx,cam_y-3,beam_z]) cyly(22,3);                     // ống kính
  if(show_beam) color([1,0,0,0.7]) translate([cx,laser_y+30,beam_z]) cyly(1.5,screen_y-laser_y-30);
}

module electronics(){
  color([0.3,0.3,0.35,0.5]) translate([30,20,bt]) cube([100,70,30]);
}

// -------------------------- TẤM CHE SÁNG TRONG SUỐT -------------------
module enclosure(){
  color([0.3,0.6,0.9,0.15]) {
    if(!open_front) translate([-wall,-wall,bt]) cube([fx+2*wall,wall,enc_h]);   // mặt trước
    translate([-wall,fy,bt])      cube([fx+2*wall,wall,enc_h]);                // mặt sau
    translate([-wall,0,bt])       cube([wall,fy,enc_h]);                       // trái
    translate([fx,0,bt])          cube([wall,fy,enc_h]);                       // phải
    translate([-wall,-wall,bt+enc_h]) cube([fx+2*wall,fy+2*wall,wall]);        // nắp
  }
}

module shield(){      // ống che giữa màn giấy và webcam
  color([0.3,0.9,0.5,0.18]) translate([cx-45,screen_y+4,bt]) cube([90,fy-screen_y-4,beam_z-bt+45]);
}

module assembly(){
  base(); linear_stage(); carriage(); optics(); electronics();
  if(show_shield) shield();
  if(show_enclosure) enclosure();
}

if(part=="assembly") assembly();
else if(part=="carriage_plate") carriage_plate();
else if(part=="rail_block") rail_block();
else if(part=="shim") shim();

/* GHI CHÚ VỀ TẤM CHE SÁNG
   - Trong suốt (acrylic/PET) chỉ giúp nhìn máy hoạt động; nó KHÔNG chặn ánh
     sáng phòng. Khi đo thật: phủ vải/bìa đen lên nắp và các mặt, hoặc dán
     phim cản sáng/màu đen, chỉ chừa ô quan sát nhỏ.
   - Ống che màn + webcam (màu xanh) là chỗ quan trọng nhất cần tối hoàn toàn.
   - Hộp phải mở được phía trước/nắp để đặt phantom và thêm tấm đệm.
   - Laser < 5 mW: hộp kín cũng giúp tia không chiếu ra ngoài (an toàn laser). */