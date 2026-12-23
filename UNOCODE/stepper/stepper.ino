#include <Arduino.h>
#include <stdlib.h>
#include <string.h>

// ============================================================================
// Điều khiển Motor quay DC của YOLO UNO KIT cắm vào cổng Grove A3-A2
// Bo mạch: ESP32-S3 / OhStem YOLO UNO
// Giao tiếp USB Serial (115200 baud) với 3D Scanner Studio
//
// Lệnh Serial (kết thúc bằng '\n'):
//   SPEED <0..100>   -> Đặt tốc độ quay theo % PWM (0 = dừng, 100 = tối đa).
//   PWM <0..255>     -> Đặt trực tiếp giá trị PWM (0..255).
//   RPM <0..12>      -> Tương thích ngược (quy đổi tuyến tính sang 0..100%).
//   DIR <1|-1>       -> Chiều quay: +1 kích chân A3 (thuận), -1 kích chân A2 (ngược).
//   START            -> Chạy motor ở tốc độ hiện tại.
//   STOP             -> Dừng motor (PWM = 0 trên cả A3 và A2) và hủy bước đang chạy.
//   STATUS           -> Trả về trạng thái hiện tại.
//   CAL_REV_MS <ms>  -> Hiệu chuẩn thời gian quay 1 vòng 360° (ms) ở tốc độ hiện tại.
//   MOVE_DEG <deg>   -> Quay góc tương đối <deg> theo xung thời gian hiệu chuẩn, dừng & báo DONE.
//   PULSE <ms>       -> Quay motor đúng <ms> mili-giây theo chiều hiện tại, dừng & báo DONE.
//   ZERO             -> Đặt vị trí góc hiện tại về 0°.
//   POS              -> Trả về góc ước lượng hiện tại và thời gian 1 vòng.
// ============================================================================

// Tự động chọn đúng cổng USB-C (COM7) trên ESP32-S3 ngay cả khi trong Arduino IDE
// đang để "USB CDC On Boot: Disabled" (khởi tạo trực tiếp HWCDC cho arduino-esp32 v3.x).
#if defined(CONFIG_IDF_TARGET_ESP32S3) && defined(ARDUINO_USB_MODE) && (ARDUINO_USB_MODE == 1) && (!defined(ARDUINO_USB_CDC_ON_BOOT) || ARDUINO_USB_CDC_ON_BOOT == 0)
#include <HWCDC.h>
HWCDC CmdUsbSerial;
#define CMD_SERIAL CmdUsbSerial
#else
#define CMD_SERIAL Serial
#endif

// Cổng Grove A3-A2 trên YOLO UNO:
// - Module quạt/motor 1 dây PWM: dây Vàng (A3) hoặc Trắng (A2).
// - Module motor cầu H 2 dây (L9110): A3 = INA, A2 = INB (đảo chiều được).
const uint8_t PIN_MOTOR_A = A3;
const uint8_t PIN_MOTOR_B = A2;

float speedPercent = 50.0f;  // Mặc định 50% khi cấp nguồn để kiểm tra motor quay ngay
int8_t direction = 1;        // +1: xuất PWM trên A3 (A2=0); -1: xuất PWM trên A2 (A3=0)
bool motorRunning = true;

// Điều khiển bước góc theo xung thời gian hiệu chuẩn (Grove A3-A2 DC motor, vòng hở)
uint32_t revDurationMs = 12000;  // Thời gian (ms) quay đủ 360° ở tốc độ quét hiện tại
float currentPosDeg = 0.0f;
bool pulseActive = false;
uint32_t pulseStartMs = 0;
uint32_t pulseDurationMs = 0;
int8_t pulseDir = 1;
float pulseDegDelta = 0.0f;

char cmdBuf[64];
uint8_t cmdLen = 0;

float normalizeAngleDeg(float deg) {
  while (deg >= 360.0f) deg -= 360.0f;
  while (deg < 0.0f) deg += 360.0f;
  return deg;
}

uint8_t currentPwmDuty() {
  if (!motorRunning || speedPercent <= 0.5f) {
    return 0;
  }
  float clamped = speedPercent;
  if (clamped > 100.0f) clamped = 100.0f;
  return static_cast<uint8_t>((clamped * 255.0f) / 100.0f + 0.5f);
}

void applyMotorOutput() {
  const uint8_t duty = currentPwmDuty();
  const int8_t activeDir = pulseActive ? pulseDir : direction;
  if (duty == 0) {
    analogWrite(PIN_MOTOR_A, 0);
    analogWrite(PIN_MOTOR_B, 0);
  } else if (activeDir >= 0) {
    analogWrite(PIN_MOTOR_B, 0);
    analogWrite(PIN_MOTOR_A, duty);
  } else {
    analogWrite(PIN_MOTOR_A, 0);
    analogWrite(PIN_MOTOR_B, duty);
  }
}

void sendStatus() {
  CMD_SERIAL.print("OK RUN=");
  CMD_SERIAL.print(motorRunning && speedPercent > 0.5f ? 1 : 0);
  CMD_SERIAL.print(" SPEED=");
  CMD_SERIAL.print(speedPercent, 0);
  CMD_SERIAL.print("% PWM=");
  CMD_SERIAL.print(currentPwmDuty());
  CMD_SERIAL.print(" DIR=");
  CMD_SERIAL.print(direction >= 0 ? 1 : -1);
  CMD_SERIAL.print(" POS_DEG=");
  CMD_SERIAL.print(currentPosDeg, 2);
  CMD_SERIAL.print(" REV_MS=");
  CMD_SERIAL.print(revDurationMs);
  CMD_SERIAL.print(" MOVING=");
  CMD_SERIAL.print(pulseActive ? 1 : 0);
  CMD_SERIAL.print(" PINS=A3(GPIO");
  CMD_SERIAL.print(PIN_MOTOR_A);
  CMD_SERIAL.print("),A2(GPIO");
  CMD_SERIAL.print(PIN_MOTOR_B);
  CMD_SERIAL.println(")");
}

void startTimedPulse(uint32_t durationMs, int8_t moveDir, float degDelta) {
  if (durationMs == 0) {
    CMD_SERIAL.print("DONE POS_DEG=");
    CMD_SERIAL.print(currentPosDeg, 2);
    CMD_SERIAL.println(" MOVED_DEG=0.00 MS=0");
    return;
  }
  if (speedPercent <= 0.5f) {
    speedPercent = 50.0f;
  }
  pulseActive = true;
  pulseStartMs = millis();
  pulseDurationMs = durationMs;
  pulseDir = (moveDir < 0) ? -1 : 1;
  pulseDegDelta = degDelta;
  motorRunning = true;
  applyMotorOutput();

  CMD_SERIAL.print("OK MOVING DEG=");
  CMD_SERIAL.print(degDelta, 2);
  CMD_SERIAL.print(" MS=");
  CMD_SERIAL.print(durationMs);
  CMD_SERIAL.print(" DIR=");
  CMD_SERIAL.println(pulseDir);
}

void updateTimedMove() {
  if (!pulseActive) {
    return;
  }
  if (static_cast<uint32_t>(millis() - pulseStartMs) >= pulseDurationMs) {
    const float movedDeg = pulseDegDelta;
    const uint32_t movedMs = pulseDurationMs;
    pulseActive = false;
    motorRunning = false;
    applyMotorOutput();
    currentPosDeg = normalizeAngleDeg(currentPosDeg + movedDeg);

    CMD_SERIAL.print("DONE POS_DEG=");
    CMD_SERIAL.print(currentPosDeg, 2);
    CMD_SERIAL.print(" MOVED_DEG=");
    CMD_SERIAL.print(movedDeg, 2);
    CMD_SERIAL.print(" MS=");
    CMD_SERIAL.println(movedMs);
  }
}

void handleCommand(const char* line) {
  while (*line == ' ' || *line == '\t') {
    line++;
  }
  if (*line == '\0') {
    return;
  }

  if (strncmp(line, "SPEED", 5) == 0 && (line[5] == ' ' || line[5] == ':' || line[5] == '=')) {
    float val = static_cast<float>(atof(line + 6));
    if (val < 0.0f) val = 0.0f;
    if (val > 100.0f) val = 100.0f;
    pulseActive = false;
    speedPercent = val;
    motorRunning = (speedPercent > 0.5f);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "PWM", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    int duty = atoi(line + 4);
    if (duty < 0) duty = 0;
    if (duty > 255) duty = 255;
    pulseActive = false;
    speedPercent = (static_cast<float>(duty) * 100.0f) / 255.0f;
    motorRunning = (duty > 0);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "RPM", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    float rpm = static_cast<float>(atof(line + 4));
    if (rpm < 0.0f) rpm = 0.0f;
    if (rpm > 12.0f) rpm = 12.0f;
    pulseActive = false;
    speedPercent = (rpm / 12.0f) * 100.0f;
    motorRunning = (speedPercent > 0.5f);
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "DIR", 3) == 0 && (line[3] == ' ' || line[3] == ':' || line[3] == '=')) {
    const int d = atoi(line + 4);
    direction = (d < 0) ? -1 : 1;
    applyMotorOutput();
    sendStatus();
  } else if (strncmp(line, "CAL_REV_MS", 10) == 0 && (line[10] == ' ' || line[10] == ':' || line[10] == '=')) {
    long ms = atol(line + 11);
    if (ms < 500) ms = 500;
    if (ms > 120000) ms = 120000;
    revDurationMs = static_cast<uint32_t>(ms);
    sendStatus();
  } else if (strncmp(line, "MOVE_DEG", 8) == 0 && (line[8] == ' ' || line[8] == ':' || line[8] == '=')) {
    float deg = static_cast<float>(atof(line + 9));
    if (deg > 360.0f) deg = 360.0f;
    if (deg < -360.0f) deg = -360.0f;
    const float absDeg = deg < 0.0f ? -deg : deg;
    const uint32_t ms = static_cast<uint32_t>((absDeg / 360.0f) * static_cast<float>(revDurationMs) + 0.5f);
    const int8_t moveDir = (deg < 0.0f) ? static_cast<int8_t>(-direction) : direction;
    startTimedPulse(ms, moveDir, deg);
  } else if (strncmp(line, "PULSE", 5) == 0 && (line[5] == ' ' || line[5] == ':' || line[5] == '=')) {
    long ms = atol(line + 6);
    if (ms < 10) ms = 10;
    if (ms > 60000) ms = 60000;
    const float estDeg = (static_cast<float>(ms) / static_cast<float>(revDurationMs)) * 360.0f;
    startTimedPulse(static_cast<uint32_t>(ms), direction, estDeg);
  } else if (strcmp(line, "ZERO") == 0) {
    currentPosDeg = 0.0f;
    sendStatus();
  } else if (strcmp(line, "POS") == 0) {
    sendStatus();
  } else if (strcmp(line, "STOP") == 0) {
    pulseActive = false;
    motorRunning = false;
    applyMotorOutput();
    sendStatus();
  } else if (strcmp(line, "START") == 0 || strcmp(line, "RUN") == 0) {
    pulseActive = false;
    if (speedPercent <= 0.5f) {
      speedPercent = 50.0f;
    }
    motorRunning = true;
    applyMotorOutput();
    sendStatus();
  } else if (strcmp(line, "STATUS") == 0 || strcmp(line, "PING") == 0) {
    sendStatus();
  } else {
    CMD_SERIAL.print("ERR UNKNOWN_CMD=");
    CMD_SERIAL.println(line);
  }
}

void pollSerialCommands() {
  while (CMD_SERIAL.available() > 0) {
    const char c = static_cast<char>(CMD_SERIAL.read());
    if (c == '\r') {
      continue;
    }
    if (c == '\n') {
      cmdBuf[cmdLen] = '\0';
      handleCommand(cmdBuf);
      cmdLen = 0;
    } else if (cmdLen < sizeof(cmdBuf) - 1) {
      cmdBuf[cmdLen++] = c;
    } else {
      cmdLen = 0;
    }
  }
}

void setup() {
  pinMode(PIN_MOTOR_A, OUTPUT);
  pinMode(PIN_MOTOR_B, OUTPUT);
  analogWrite(PIN_MOTOR_A, 0);
  analogWrite(PIN_MOTOR_B, 0);

  CMD_SERIAL.begin(115200);
  applyMotorOutput();
}

void loop() {
  pollSerialCommands();
  updateTimedMove();
  yield();
}
