-- Runs a .luau exported by Glint outside Roblox, with a minimal fake environment.
-- Usage: lune run tests/luau/mock.luau <path to the .luau>
-- Output: one line per fact, `key=value`.

local process = require("@lune/process")
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local task = require("@lune/task")

local path = process.args[1]
assert(path, "missing the .luau path")

local emits = {}
local instances = {}
local destroyed = 0

local MetaInst = {}
MetaInst.__index = MetaInst

function MetaInst:Emit(n)
	local name = self.Name or self.ClassName
	emits[name] = (emits[name] or 0) + n
end

function MetaInst:Destroy()
	if self._destroyed then return end
	self._destroyed = true
	destroyed += 1
	for _, child in ipairs(instances) do
		if child.Parent == self then child:Destroy() end
	end
	self.Parent = nil
end

function MetaInst:FindFirstChild(name)
	for _, child in ipairs(instances) do
		if child.Parent == self and child.Name == name and not child._destroyed then return child end
	end
	return nil
end

-- No waiting in the mock: a child that is not there yet is not coming.
function MetaInst:WaitForChild(name)
	return self:FindFirstChild(name)
end

function MetaInst:FindFirstChildWhichIsA(class, recursive)
	for _, child in ipairs(instances) do
		if child.Parent == self and not child._destroyed then
			if child.ClassName == class then return child end
			local found = recursive and child:FindFirstChildWhichIsA(class, true)
			if found then return found end
		end
	end
	return nil
end

-- Copies the fields (not the Parent): a clone starts with no parent, as in Roblox.
function MetaInst:Clone()
	local copy = setmetatable({}, MetaInst)
	for k, v in pairs(self) do
		if k ~= "Parent" and k ~= "_destroyed" then copy[k] = v end
	end
	table.insert(instances, copy)
	return copy
end

-- Fake CFrame: position only, no rotation. Enough for `ctx.<anchor>.CFrame * CFrame.new(x, y, z)`.
local CFrame = {}
local MetaCFrame = {}
MetaCFrame.__index = MetaCFrame
MetaCFrame.__mul = function(a, b)
	return CFrame.new(a.X + b.X, a.Y + b.Y, a.Z + b.Z)
end
function CFrame.new(x, y, z)
	return setmetatable({ X = x or 0, Y = y or 0, Z = z or 0 }, MetaCFrame)
end

local Instance = {}
function Instance.new(class)
	local inst = setmetatable({ ClassName = class }, MetaInst)
	table.insert(instances, inst)
	return inst
end

-- Character anchor or CurrentCamera: it exists before the effect, so it is not added to `instances`.
local function anchor(name)
	return setmetatable({ Name = name, CFrame = CFrame.new() }, MetaInst)
end

local workspace = anchor("Workspace")
workspace.CurrentCamera = anchor("CurrentCamera")
local replicated = anchor("ReplicatedStorage")

-- Ids passed to LoadAsset, in order. Each one comes back as a Model with one MeshPart inside,
-- except 404: an empty Model, as an asset without a MeshPart.
local loaded = {}
local InsertService = {}
function InsertService:LoadAsset(id)
	table.insert(loaded, tostring(id))
	local model = Instance.new("Model")
	if tostring(id) ~= "404" then Instance.new("MeshPart").Parent = model end
	return model
end

local tweens = 0
local TweenService = {}
function TweenService:Create(obj, _info, props)
	return {
		Play = function(_self)
			for k, v in pairs(props) do obj[k] = v end
			tweens += 1
		end,
	}
end

local function constructor(name)
	return {
		new = function(...)
			return { kind = name, args = { ... } }
		end,
	}
end

local Enum = setmetatable({}, {
	__index = function(_, kind)
		return setmetatable({}, {
			__index = function(_, value) return kind .. "." .. value end,
		})
	end,
})

local env = setmetatable({
	game = {
		GetService = function(_, name)
			local services = { TweenService = TweenService, InsertService = InsertService, ReplicatedStorage = replicated }
			return services[name]
		end,
	},
	workspace = workspace,
	Instance = Instance,
	CFrame = CFrame,
	Vector3 = constructor("Vector3"),
	Vector2 = constructor("Vector2"),
	Color3 = { fromRGB = function(...) return { kind = "Color3", args = { ... } } end },
	NumberRange = constructor("NumberRange"),
	NumberSequence = constructor("NumberSequence"),
	NumberSequenceKeypoint = constructor("NumberSequenceKeypoint"),
	ColorSequence = constructor("ColorSequence"),
	ColorSequenceKeypoint = constructor("ColorSequenceKeypoint"),
	TweenInfo = constructor("TweenInfo"),
	Enum = Enum,
	task = task,
}, { __index = _G })

local ok, err = pcall(function()
	local source = fs.readFile(path)
	local M = luau.load(source, { environment = env })()
	-- The mock is the server: a module with meshes loads them first, as GlintMeshLoader does.
	if M.preload then M.preload() end
	M.play({
		root = anchor("root"),
		hand = anchor("hand"),
		["weapon.base"] = anchor("weapon.base"),
		["weapon.tip"] = anchor("weapon.tip"),
		target = anchor("target"),
		marks = { 0, 0.3 },
	})
	task.wait(2.5)
end)

local alive = 0
for _, inst in ipairs(instances) do
	if not inst._destroyed then alive += 1 end
end

local names = {}
for name in pairs(emits) do table.insert(names, name) end
table.sort(names)
for _, name in ipairs(names) do
	print(string.format("emit.%s=%d", name, emits[name]))
end

-- Ids that preload asked for, and the templates it left in GlintMeshes.
local function show(v)
	if type(v) ~= "table" then return tostring(v) end
	local parts = {}
	for _, a in ipairs(v.args or {}) do table.insert(parts, tostring(a)) end
	return (v.kind or "?") .. "(" .. table.concat(parts, ",") .. ")"
end
local folder = replicated:FindFirstChild("GlintMeshes")
local templates = {}
for _, inst in ipairs(instances) do
	if folder and inst.Parent == folder then table.insert(templates, inst.Name .. ":" .. inst.ClassName) end
end
print("loaded=" .. table.concat(loaded, ","))
print("glintmeshes=" .. table.concat(templates, ","))

-- The test effects' probes: `w` (MeshPart, printed as mesh.w) and `p` (Part, printed as part.p). Their props after
-- play, and whether each was destroyed. Only the objects that exist show up.
local probes = { w = "mesh.w", p = "part.p" }
for _, inst in ipairs(instances) do
	local label = probes[inst.Name]
	if label and (inst.ClassName == "MeshPart" or inst.ClassName == "Part") then
		for _, prop in ipairs({ "Size", "Material", "Color", "Anchored", "CanCollide", "CanQuery", "Transparency", "Orientation" }) do
			print(string.format("%s.%s=%s", label, prop, show(inst[prop])))
		end
		print(string.format("%s.destroyed=%s", label, tostring(inst._destroyed == true)))
	end
end

print(string.format("tweens=%d", tweens))
print(string.format("created=%d", #instances))
print(string.format("destroyed=%d", destroyed))
print(string.format("alive=%d", alive))
print("error=" .. (ok and "none" or tostring(err)))
