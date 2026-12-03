# Reads one value from .env without running the file as code.
env_value() {
  local line
  line=$(grep -m1 "^$1=" .env) || { echo "$1 is missing in .env" >&2; return 1; }
  printf '%s' "${line#*=}"
}
