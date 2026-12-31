# Answers what a Kravo program asks of a Ruby file (see bridge/bridge.kv).
require "json"
module KravoBridge
  ASKED = IO.for_fd(3, "r:UTF-8")
  TOLD = IO.for_fd(4, "w:UTF-8")
  HELD = {}
  START = JSON.parse(ASKED.gets || "{}")
  $0 = START["path"]
  $stdout.sync = false

  # What JSON does not know, as something it does.
  def self.plain(v)
    case v
    when nil, true, false, String then v
    when Symbol then v.to_s
    when Integer
      raise RangeError, "#{v} is too large for Kravo" unless v.between?(-2**63, 2**63 - 1)
      v
    when Float
      raise RangeError, "#{v} cannot be sent to Kravo" unless v.finite?
      v
    when Array then v.map { |x| plain(x) }
    when Hash then v.to_h { |k, x| [k.to_s, plain(x)] }
    when Struct then v.to_h.to_h { |k, x| [k.to_s, plain(x)] }
    when Range, Enumerator then v.to_a.map { |x| plain(x) }
    else
      return v.iso8601 if v.respond_to?(:iso8601)
      return v.to_a.map { |x| plain(x) } if defined?(Set) && v.is_a?(Set)
      HELD[HELD.size + 1] = v
      { "__held__" => HELD.size, "type" => v.class.name }
    end
  end

  def self.back(v)
    case v
    when Array then v.map { |x| back(x) }
    when Hash
      return HELD[v["__held__"]] if v.key?("__held__")
      v.transform_values { |x| back(x) }
    else v
    end
  end

  def self.where(e)
    line = (e.backtrace || []).find { |l| l.start_with?(START["path"] + ":") }
    line = e.message if e.is_a?(SyntaxError)
    number = line && line[/\A#{Regexp.escape(START["path"])}:(\d+)/, 1]
    number ? "#{START["file"]}:#{number}" : START["file"]
  end

  def self.call(name, args, main)
    names = args.last.is_a?(Hash) && args.last.key?("__keys__") ? args.pop["__keys__"].transform_keys(&:to_sym) : {}
    target = main
    *owner, name = name.split(".")
    target = Object.const_get(owner.join("::")) unless owner.empty?
    raise NameError, "there is no function '#{name}'" unless target.respond_to?(name, true)
    names.empty? ? target.send(name, *args) : target.send(name, *args, **names)
  end

  def self.run(main)
    broken = nil
    loaded = false
    while (line = ASKED.gets)
      begin
        raise broken if broken
        unless loaded
          begin
            $LOAD_PATH.unshift(File.dirname(START["path"]))
            eval(START["text"], TOPLEVEL_BINDING, START["path"], 1)
            loaded = true
          rescue Exception => e
            broken = e
            raise
          end
        end
        name, *args = JSON.parse(line)
        args = back(args) if line.include?('"__held__"')
        answer = JSON.generate([plain(call(name, args, main))])
      rescue Exception => e
        text = e.is_a?(SyntaxError) ? e.message.lines.last(1).join.strip : e.message
        answer = JSON.generate({ err: "#{e.class}: #{text}", at: where(e) })
      end
      $stdout.flush
      TOLD.write(answer, "\n")
      TOLD.flush
    end
  end
end
KravoBridge.run(self)
